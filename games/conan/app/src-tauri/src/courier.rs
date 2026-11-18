//! The courier: the relay between the window and the install's Overwatch (`gui-plumbing.md` §4).
//! It carries the window's requests to the Overwatch and the Overwatch's welcome, events and loss
//! back to the window, and decides nothing about the server. One install is watched at a time;
//! choosing another ends the watch on the first, which leaves its Overwatch and server as they are.
//!
//! A lost Overwatch is said at once (the window shows Unknown, "Overwatch not reachable", never its
//! last state), and the courier looks for it again at each `LOOK`. An Overwatch that isn't running
//! is started once (`summons`) when the watch begins and after each loss, never in a loop: a
//! start that was refused waits for the window to ask again. Snapshots travel as events like any
//! other, and the window's client orders them by revision (`ui/src/client.ts`).

use std::time::Duration;

use conan_dlo::install::Install;
use mosaic_core::conduit::client::Client;
use mosaic_core::conduit::relay::{Delivery, Parcel};
use mosaic_core::conduit::{Error as WireError, Role, code as conduit_code};
use serde_json::Value;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::{Mutex, mpsc, oneshot};

use crate::{roster, summons};

/// How often a lost Overwatch is looked for. A display and reconnection cadence, never a
/// decision about the server (`CLAUDE.md` §2).
const LOOK: Duration = Duration::from_secs(1);
/// Requests waiting for the courier; one more is refused, never queued without bound.
const REQUEST_QUEUE: usize = 16;
/// The event the window hears deliveries on.
const DELIVERY_EVENT: &str = "conduit";
/// How this window names itself to the Overwatch.
const CLIENT_NAME: &str = "mosaic-conan-app";

pub mod code {
    /// The window asked for something before choosing an install to watch.
    pub const NOT_WATCHING: &str = "not_watching";
    /// The courier's queue of requests is full: the window is asking faster than it's answered.
    pub const COURIER_BUSY: &str = "courier_busy";
}

struct Request {
    method: String,
    params: Value,
    reply: oneshot::Sender<Result<Value, WireError>>,
}

struct Watch {
    install: String,
    requests: mpsc::Sender<Request>,
    task: JoinHandle<()>,
}

/// The courier's state: the one watch, if any.
#[derive(Default)]
pub struct Courier {
    watch: Mutex<Option<Watch>>,
}

/// Watches `install` (a roster id) from now on, ending any other watch. The Overwatch's welcome
/// and events follow as `conduit` events, or its loss.
#[tauri::command]
pub async fn watch(app: AppHandle, courier: State<'_, Courier>, install: String) -> Result<(), WireError> {
    let opened = roster::find(&install)?;
    let mut current = courier.watch.lock().await;
    if let Some(old) = current.take() {
        // Ends this window's connection only; the Overwatch and its server carry on.
        old.task.abort();
    }
    let (requests, received) = mpsc::channel(REQUEST_QUEUE);
    let task = tauri::async_runtime::spawn(relay(app, install.clone(), opened, received));
    *current = Some(Watch { install, requests, task });
    Ok(())
}

/// One request to the watched install's Overwatch: its result, or its typed error.
#[tauri::command]
pub async fn call(courier: State<'_, Courier>, install: String, method: String, params: Value) -> Result<Value, WireError> {
    let requests = {
        let current = courier.watch.lock().await;
        match current.as_ref() {
            Some(watch) if watch.install == install => watch.requests.clone(),
            _ => return Err(WireError::new(code::NOT_WATCHING, "This window isn't watching that install").with("install", install)),
        }
    };
    let (reply, answer) = oneshot::channel();
    requests.try_send(Request { method, params, reply }).map_err(|_| {
        WireError::new(code::COURIER_BUSY, "The window is asking faster than the Overwatch answers; try again")
    })?;
    answer.await.map_err(|_| WireError::new(conduit_code::CONNECTION_CLOSED, "The watch ended before the Overwatch answered"))?
}

/// How a connection's relay ended.
enum Ended {
    /// The window stopped watching: the relay ends.
    Closed,
    /// The Overwatch can't be reached any more.
    Lost(WireError),
}

/// The watch: reach the Overwatch, relay until it's lost, look again, until the window stops
/// watching.
async fn relay(app: AppHandle, id: String, install: Install, mut requests: mpsc::Receiver<Request>) {
    let deliver = |delivery: Delivery| {
        let _ = app.emit(DELIVERY_EVENT, Parcel { install: id.clone(), delivery });
    };
    let mut may_summon = true;
    let mut said: Option<WireError> = None;
    loop {
        let lost = match reach(&install, &mut may_summon).await {
            Ok((client, overwatch_version, snapshot)) => {
                said = None;
                deliver(Delivery::Welcome { overwatch_version, snapshot });
                match serve(client, &mut requests, &deliver).await {
                    Ended::Closed => return,
                    Ended::Lost(error) => {
                        // The Overwatch may have died: it's started once more, as on opening.
                        may_summon = true;
                        error
                    }
                }
            }
            Err(error) => error,
        };
        // Said once per change, not at every look.
        if said.as_ref() != Some(&lost) {
            deliver(Delivery::Lost { error: lost.clone() });
            said = Some(lost.clone());
        }
        if !wait_answering(&mut requests, &lost).await {
            return;
        }
    }
}

/// Connects to the install's Overwatch, starting it first when none is running and a start may
/// still be tried. Returns the connection with its welcome.
async fn reach(install: &Install, may_summon: &mut bool) -> Result<(Client, String, Value), WireError> {
    let pipe = install.overwatch_pipe_name().map_err(|error| error.wire().clone())?;
    match Client::connect(&pipe, CLIENT_NAME, Role::Operator).await {
        Ok((client, welcome)) => Ok((client, welcome.overwatch_version, welcome.snapshot)),
        Err(error) if error.code == conduit_code::OVERWATCH_NOT_RUNNING && *may_summon => {
            *may_summon = false;
            summons::summon(install).await?;
            let (client, welcome) = Client::connect(&pipe, CLIENT_NAME, Role::Operator).await?;
            Ok((client, welcome.overwatch_version, welcome.snapshot))
        }
        Err(error) => Err(error),
    }
}

/// What woke the relay.
enum Woke {
    Request(Option<Request>),
    Arrival(Result<(), WireError>),
}

/// Relays one connection: each request in turn, and every event as it arrives. Waiting for an
/// event consumes nothing (`Client::arrival`), so a request can always cut in.
async fn serve(mut client: Client, requests: &mut mpsc::Receiver<Request>, deliver: &impl Fn(Delivery)) -> Ended {
    loop {
        let woke = tokio::select! {
            request = requests.recv() => Woke::Request(request),
            arrived = client.arrival() => Woke::Arrival(arrived),
        };
        match woke {
            Woke::Request(None) => return Ended::Closed,
            Woke::Request(Some(request)) => {
                let answer = client.call(&request.method, request.params).await;
                let lost = answer.as_ref().err().filter(|error| connection_lost(error)).cloned();
                let _ = request.reply.send(answer);
                if let Some(error) = lost {
                    return Ended::Lost(error);
                }
            }
            Woke::Arrival(arrived) => match arrived {
                Err(error) => return Ended::Lost(error),
                Ok(()) => match client.next_event().await {
                    Ok((event, data)) => deliver(Delivery::Event { event, data }),
                    Err(error) => return Ended::Lost(error),
                },
            },
        }
    }
}

/// Waits a `LOOK` before the next attempt, answering every request meanwhile with the loss.
/// False when the window has stopped watching.
async fn wait_answering(requests: &mut mpsc::Receiver<Request>, lost: &WireError) -> bool {
    let look = tokio::time::sleep(LOOK);
    tokio::pin!(look);
    loop {
        tokio::select! {
            () = &mut look => return true,
            request = requests.recv() => match request {
                None => return false,
                Some(request) => {
                    let _ = request.reply.send(Err(lost.clone()));
                }
            },
        }
    }
}

/// Whether a call's error means the connection itself is gone, rather than the Overwatch's answer.
fn connection_lost(error: &WireError) -> bool {
    [
        conduit_code::TRANSPORT,
        conduit_code::CONNECTION_CLOSED,
        conduit_code::MALFORMED_MESSAGE,
        conduit_code::EVENT_BACKLOG,
    ]
    .contains(&error.code.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_broken_connection_is_a_loss_never_the_overwatch_s_own_refusal() {
        assert!(connection_lost(&WireError::new(conduit_code::TRANSPORT, "x")));
        assert!(connection_lost(&WireError::new(conduit_code::CONNECTION_CLOSED, "x")));
        assert!(!connection_lost(&WireError::new("not_running", "x")));
        assert!(!connection_lost(&WireError::new(conduit_code::OBSERVER_CANNOT_COMMAND, "x")));
    }
}
