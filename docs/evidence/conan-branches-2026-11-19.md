# Conan's Steam branches: Enhanced is `public`, Legacy is `conan-exiles-legacy` (2026-11-19)

**Provisional.** Read from `api.steamcmd.net` (a public, third-party JSON mirror of SteamCMD's
`app_info`), because running Mosaic's own SteamCMD was blocked in the session and waits for the
user. *Verify* every value below with `steamcmd +login anonymous +app_info_update 1
+app_info_print 443030` before anything depends on it.

Mosaic's own SteamCMD for the DSL test install was fetched the same day from Valve's URL
(`https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip`, 774,825 bytes, SHA-256
`7669b170dee42db8ee2273775ed7dfb2d173bdba1b849f70d2c7b379290bce13`) into that install's scratch
data folder; `steamcmd.exe` carries a valid Authenticode signature, signer `CN=Valve`. It has not
been run.

## 1. Found (mirror, `_change_number` 41244517 for 443030, 41244484 for 440900)

| App | Branch | Build id | Description | Updated (Unix time) |
|---|---|---|---|---|
| 443030, "Conan Exiles Dedicated Server" | `public` | 26672347 | — | build 1794689681, branch 1794747851 |
| 443030 | `conan-exiles-legacy` | 24269196 | "UE4 version of Conan Exiles Dedicated Server." | build 1784338909, branch 1785246307 |
| 440900, "Conan Exiles Enhanced" (the client) | `public` | 26668213 | — | build 1794669101, branch 1794747925 |
| 440900 | `conan-exiles-legacy` | 24269177 | "UE4 version of Conan Exiles." | build 1784338797, branch 1785247205 |

Neither branch carries `pwdrequired`. Both apps report `privatebranches: 1` (branches not listed
publicly exist).

## 2. What it means, read against the installs

- **Enhanced is the default (`public`) branch; Legacy is `conan-exiles-legacy`.** The client app
  440900 is itself named "Conan Exiles Enhanced"; Legacy is its UE4 branch.
- **The DSL install is on `public` 26672347** after the user's update of 2026-11-19 (its
  `appmanifest_443030.acf` `buildid`), matching the mirror's latest. **The `C:\Mosaic` install is
  still on 25792439**, behind both branches' current builds (read only, not touched).
- **The client is on `public` 26668213,** the mirror's latest for 440900. A server and client
  build id never match each other (different apps); which server build a client accepts isn't in
  this data (*verify*).
- **Funcom's launcher passes `-beta default`** for app 443030 (`conan-mods.md` finding 4);
  whether SteamCMD treats `default` as `public` is *verify*.

## 3. Updated 2026-11-19, later: what the install records, and Steam's Workshop answer

Read only: the DSL install's `steamapps\appmanifest_443030.acf` and
`steamapps\workshop\appworkshop_440900.acf`; one keyless request to Steam's Web API,
`POST http://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/` with
`itemcount` and `publishedfileids[n]` (plain HTTP answers 200, as HTTPS does).

- **Both manifests are Valve KeyValues text:** quoted keys, quoted values, `{ }` blocks, tabs.
  `appmanifest_443030.acf` holds `buildid` (26672347), `TargetBuildID`, `StateFlags` (4) and,
  in two blocks, `BetaKey` = `public`. Its `LastOwner` is a Steam id: never copied anywhere.
- **`appworkshop_440900.acf`** holds `WorkshopItemsInstalled`, one block per item id, each with
  `size`, `timeupdated` and `manifest`. The top-level `TimeLastUpdated`, `LastBuildID` read `0`.
- **Steam's answer per item:** `result` (1 found; **9** for an id that doesn't exist),
  `title`, `time_updated`, `file_size`, `hcontent_file`, `preview_url`, `consumer_app_id`
  (440900), `visibility`, `banned`, and the author's Steam id (never kept). For item 3721090132,
  `time_updated` 1793135402 = the acf's `timeupdated`, and **`hcontent_file`
  971376401902372737 = the acf's `manifest`**: the installed content can be compared by its
  manifest id, not only by time.
- **The pictures are on `images.steamusercontent.com`** (`preview_url`), for A4.3's cards.
- The full answer carries each item's whole description (kilobytes per item): a check of a
  hundred mods reads its answer bounded, never unbounded.

## 4. Updated 2026-11-19, later: confirmed with Mosaic's own SteamCMD

The user ran the install's own SteamCMD (`+login anonymous +app_info_update 1 +app_info_print
443030 +quit`) from PowerShell, its output redirected to a file (UTF-16, CRLF). Kept trimmed as
`games/conan/manager/tests/fixtures/appinfo-443030.txt`.

- **§1's values hold:** `depots` → `branches` → `public` buildid 26672347 and
  `conan-exiles-legacy` buildid 24269196 with its description, `privatebranches` 1; change number
  41244517. The mirror's values were right.
- **The output's shape:** SteamCMD's banner and its login lines (`Connecting anonymously to Steam
  Public...OK`), then `AppID : 443030, change number : 41244517/41244517, last change : …`, then
  the app's KeyValues block from the line `"443030"` to its closing `}` at the start of a line,
  then `Unloading Steam API...OK` and SteamCMD's own self-update lines (this was its first run:
  `Downloading update (… of 30,203 KB)`). The block is what's read; the lines around it aren't.
- **No account was used:** an anonymous login reads the app's info. Nothing in the install was
  touched; SteamCMD wrote only into its own folder (its update, its logs).

## 5. Updated 2026-11-20: SteamCMD's own update is signed by another Valve certificate

Read with `Get-AuthenticodeSignature` on the install's SteamCMD after its first run (which
updated it, §4), and from the Overwatch's first live update check, which refused it.

- **The zip's `steamcmd.exe`** (1,687,464 bytes): `CN=Valve, OU=Digital ID Class 3 - Microsoft
  Software Validation v2, O=Valve, S=Washington, C=US`.
- **After SteamCMD updated itself** (5,514,904 bytes): `CN=Valve Corp., O=Valve Corp.,
  L=Bellevue, S=Washington, C=US`, issued by `DigiCert Trusted G4 Code Signing RSA4096 SHA384
  2021 CA1`; Windows reports the signature Valid.
- So the display name the check compares is `Valve` for a fresh fetch and `Valve Corp.` from
  the first run on. The check first accepted only `Valve` and refused the updated program
  ("signed by Valve Corp., not by Valve; it isn't run"): safe, but wrong. It now accepts both
  names, and no other.

## 6. Updated 2026-11-21: a Workshop search through Steam's Web API

The user's own Steam Web API key, typed by the user into the Mods screen and kept by the
Overwatch (never seen, logged or journaled). One search through the Overwatch's
`search_workshop`: `GET https://api.steampowered.com/IPublishedFileService/QueryFiles/v1/` with
`appid=440900`, `query_type=0`, `numperpage=30`, `page`, `return_previews=true`,
`return_metadata=true` and `search_text`.

- **"pickup", page 1:** `total` 40; 30 items, each with `publishedfileid`, `title`, a
  `preview_url` on `images.steamusercontent.com`, and `file_size` (a string). First:
  "Pickup+" (864199675, 1,367,081 bytes), then "Better Thralls v3.6.2 (Enhanced)", then
  "Pickup+_Legacy". Page 2: the remaining 10.
- **Legacy and Enhanced mods come mixed** in the same app's results (titles say which); the reply
  fields read don't say which build a mod is for (*verify* whether another field does).
- **Mature content:** whether the reply hides items marked for adults, as Steam's page gate does,
  isn't seen in these results (*verify*: no flag was read).
- **Updated the same day: an id is found by the search.** `search_text=864199675` answers
  `total` 2, the first item being 864199675 ("Pickup+") itself; `search_text=Pickup` answers 40,
  the same item first. So a search box covers what an "add by id" box did.

**Updated 2026-12-24: the search refuses a request without a key.** One `GET` of
`IPublishedFileService/QueryFiles/v1/` with `appid=440900`, `query_type=0`, `numperpage=1` and
`search_text=map`, no `key`, answered HTTP 403: "Access is denied. Retrying will not help. Please
verify your `key=` parameter." SteamCMD's anonymous login has no search command; it downloads
and reads app info only (`steamcmd.rs`). The keyless `GetPublishedFileDetails` (§ above) answers
for ids already known, so only the search needs the key.

**Updated later on 2026-12-24: Steam's own Workshop page answers a search signed out, with no
gate.** The user said he browses Conan's Workshop on Steam's site without signing in. One signed-out
`GET` of `https://steamcommunity.com/workshop/browse/?appid=440900&searchtext=map&browsesort=trend&section=readytouseitems`
(a browser user agent, no cookies) returned 324 KB of HTML titled "The Steam Workshop for Conan
Exiles Enhanced". The page is drawn by script; its results come in a `valve-ssr-data` JSON block
(`loaderData`, strings within strings): 30 results for page 1, each with `publishedfileid`,
`title`, `preview_url` and more, and `total_count` 803, `total_pages` 27, `num_per_page` 30. No
content gate appeared, unlike the browser seen on 2026-11-20 (amendment of that date in
`conan-mods.md`). *Verify* before building on it: whether a mature-tagged item is held back signed
out, and how stable the block's shape is. It is an undocumented page format, not an API.
