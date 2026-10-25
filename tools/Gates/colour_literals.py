"""Colour values in ui/ source. ui/ holds no colour: every colour is a theme-contract
token that each app's theme fills (gui-plumbing.md §6).

Found per line: hex colours, colour functions, and colour keywords used as a CSS value
or inside a quoted string. Named colours count anywhere a value can stand; system colours
(`Canvas`, `Field` …) only after a colour property, because they double as ordinary words.
`transparent` and `currentColor` carry no palette, and a custom property such as
`var(--red)` is a token name, so none of those is a colour here.
"""

import re


HEX = re.compile(r"(?<![\w&])#[0-9a-fA-F]{3,8}(?![\w-])")
FUNCTION = re.compile(
    r"(?<![\w-])(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color-mix|color|light-dark)\s*\(",
    re.IGNORECASE,
)
DECLARATION = re.compile(r"([A-Za-z][\w-]*)\s*:\s*([^;{}\n]+)")
QUOTED = re.compile(r"(['\"`])((?:\\.|(?!\1)[^\\\n])*)\1")
TOKEN = re.compile(r"-*[A-Za-z][A-Za-z0-9-]*")
COLOUR_PROPERTY = re.compile(
    r"colou?r|background|border|outline|fill|stroke|shadow|caret|accent|decoration|rule",
    re.IGNORECASE,
)

# CSS Color 4 named colours.
NAMED = frozenset("""
    aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue
    blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk
    crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki
    darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen
    darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue
    dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro
    ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo
    ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral
    lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon
    lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime
    limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple
    mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred
    midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab
    orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip
    peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue
    saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue
    slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet
    wheat white whitesmoke yellow yellowgreen
""".split())

# CSS Color 4 system colours.
SYSTEM = frozenset(name.lower() for name in """
    AccentColor AccentColorText ActiveText ButtonBorder ButtonFace ButtonText Canvas
    CanvasText Field FieldText GrayText Highlight HighlightText LinkText Mark MarkText
    SelectedItem SelectedItemText VisitedText
""".split())


def keywords(value, palette):
    return [token for token in TOKEN.findall(value) if token.lower() in palette]


def colour_literals(line):
    """Return the colour literals one line of ui/ source contains, in order of appearance."""
    found = [match.group(0) for match in HEX.finditer(line)]
    found += [match.group(0).rstrip("( \t") for match in FUNCTION.finditer(line)]
    for match in DECLARATION.finditer(line):
        palette = NAMED | SYSTEM if COLOUR_PROPERTY.search(match.group(1)) else NAMED
        found += keywords(match.group(2), palette)
    for match in QUOTED.finditer(line):
        found += keywords(match.group(2), NAMED)
    return list(dict.fromkeys(found))
