// Stylus tables retain upstream order and duplicate entries.

pub(in crate::__bundled::codemirror_legacy_modes::legacy_modes::typeset_modes) const AUTOCOMPLETE: &[&str] = &HINT_WORDS;

static HINT_WORDS: [&str; 1202] = {
    let groups = [
        TAGS,
        DOCUMENT_TYPES,
        MEDIA_TYPES,
        MEDIA_FEATURES,
        PROPERTIES,
        NONSTANDARD_PROPERTIES,
        COLORS,
        VALUES,
        FONTS,
        WORD_OPERATORS,
        BLOCK,
        ATOMS,
        DEFS,
    ];
    let mut words = [""; 1202];
    let mut group = 0;
    let mut count = 0;
    while group < groups.len() {
        let mut index = 0;
        while index < groups[group].len() {
            words[count] = groups[group][index];
            count += 1;
            index += 1;
        }
        group += 1;
    }
    assert!(count == words.len());
    words
};

#[rustfmt::skip]
pub(super) const TAGS: &[&str] = &[
    "a", "abbr", "address", "area", "article", "aside", "audio", "b", "base", "bdi", "bdo",
    "bgsound", "blockquote", "body", "br", "button", "canvas", "caption", "cite", "code",
    "col", "colgroup", "data", "datalist", "dd", "del", "details", "dfn", "div", "dl", "dt",
    "em", "embed", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3",
    "h4", "h5", "h6", "head", "header", "hgroup", "hr", "html", "i", "iframe", "img", "input",
    "ins", "kbd", "keygen", "label", "legend", "li", "link", "main", "map", "mark", "marquee",
    "menu", "menuitem", "meta", "meter", "nav", "nobr", "noframes", "noscript", "object",
    "ol", "optgroup", "option", "output", "p", "param", "pre", "progress", "q", "rp", "rt",
    "ruby", "s", "samp", "script", "section", "select", "small", "source", "span", "strong",
    "style", "sub", "summary", "sup", "table", "tbody", "td", "textarea", "tfoot", "th",
    "thead", "time", "tr", "track", "u", "ul", "var", "video",
];

#[rustfmt::skip]
pub(super) const DOCUMENT_TYPES: &[&str] = &[
    "domain", "regexp", "url-prefix", "url",
];

#[rustfmt::skip]
pub(super) const MEDIA_TYPES: &[&str] = &[
    "all", "aural", "braille", "handheld", "print", "projection", "screen", "tty", "tv",
    "embossed",
];

#[rustfmt::skip]
pub(super) const MEDIA_FEATURES: &[&str] = &[
    "width", "min-width", "max-width", "height", "min-height", "max-height", "device-width",
    "min-device-width", "max-device-width", "device-height", "min-device-height",
    "max-device-height", "aspect-ratio", "min-aspect-ratio", "max-aspect-ratio",
    "device-aspect-ratio", "min-device-aspect-ratio", "max-device-aspect-ratio", "color",
    "min-color", "max-color", "color-index", "min-color-index", "max-color-index",
    "monochrome", "min-monochrome", "max-monochrome", "resolution", "min-resolution",
    "max-resolution", "scan", "grid", "dynamic-range", "video-dynamic-range",
];

#[rustfmt::skip]
pub(super) const PROPERTIES: &[&str] = &[
    "align-content", "align-items", "align-self", "alignment-adjust", "alignment-baseline",
    "anchor-point", "animation", "animation-delay", "animation-direction",
    "animation-duration", "animation-fill-mode", "animation-iteration-count",
    "animation-name", "animation-play-state", "animation-timing-function", "appearance",
    "azimuth", "backface-visibility", "background", "background-attachment",
    "background-clip", "background-color", "background-image", "background-origin",
    "background-position", "background-repeat", "background-size", "baseline-shift",
    "binding", "bleed", "bookmark-label", "bookmark-level", "bookmark-state",
    "bookmark-target", "border", "border-bottom", "border-bottom-color",
    "border-bottom-left-radius", "border-bottom-right-radius", "border-bottom-style",
    "border-bottom-width", "border-collapse", "border-color", "border-image",
    "border-image-outset", "border-image-repeat", "border-image-slice", "border-image-source",
    "border-image-width", "border-left", "border-left-color", "border-left-style",
    "border-left-width", "border-radius", "border-right", "border-right-color",
    "border-right-style", "border-right-width", "border-spacing", "border-style",
    "border-top", "border-top-color", "border-top-left-radius", "border-top-right-radius",
    "border-top-style", "border-top-width", "border-width", "bottom", "box-decoration-break",
    "box-shadow", "box-sizing", "break-after", "break-before", "break-inside", "caption-side",
    "clear", "clip", "color", "color-profile", "column-count", "column-fill", "column-gap",
    "column-rule", "column-rule-color", "column-rule-style", "column-rule-width",
    "column-span", "column-width", "columns", "content", "counter-increment", "counter-reset",
    "crop", "cue", "cue-after", "cue-before", "cursor", "direction", "display",
    "dominant-baseline", "drop-initial-after-adjust", "drop-initial-after-align",
    "drop-initial-before-adjust", "drop-initial-before-align", "drop-initial-size",
    "drop-initial-value", "elevation", "empty-cells", "fit", "fit-position", "flex",
    "flex-basis", "flex-direction", "flex-flow", "flex-grow", "flex-shrink", "flex-wrap",
    "float", "float-offset", "flow-from", "flow-into", "font", "font-feature-settings",
    "font-family", "font-kerning", "font-language-override", "font-size", "font-size-adjust",
    "font-stretch", "font-style", "font-synthesis", "font-variant", "font-variant-alternates",
    "font-variant-caps", "font-variant-east-asian", "font-variant-ligatures",
    "font-variant-numeric", "font-variant-position", "font-weight", "grid", "grid-area",
    "grid-auto-columns", "grid-auto-flow", "grid-auto-position", "grid-auto-rows",
    "grid-column", "grid-column-end", "grid-column-start", "grid-row", "grid-row-end",
    "grid-row-start", "grid-template", "grid-template-areas", "grid-template-columns",
    "grid-template-rows", "hanging-punctuation", "height", "hyphens", "icon",
    "image-orientation", "image-rendering", "image-resolution", "inline-box-align",
    "justify-content", "left", "letter-spacing", "line-break", "line-height", "line-stacking",
    "line-stacking-ruby", "line-stacking-shift", "line-stacking-strategy", "list-style",
    "list-style-image", "list-style-position", "list-style-type", "margin", "margin-bottom",
    "margin-left", "margin-right", "margin-top", "marker-offset", "marks",
    "marquee-direction", "marquee-loop", "marquee-play-count", "marquee-speed",
    "marquee-style", "max-height", "max-width", "min-height", "min-width", "move-to",
    "nav-down", "nav-index", "nav-left", "nav-right", "nav-up", "object-fit",
    "object-position", "opacity", "order", "orphans", "outline", "outline-color",
    "outline-offset", "outline-style", "outline-width", "overflow", "overflow-style",
    "overflow-wrap", "overflow-x", "overflow-y", "padding", "padding-bottom", "padding-left",
    "padding-right", "padding-top", "page", "page-break-after", "page-break-before",
    "page-break-inside", "page-policy", "pause", "pause-after", "pause-before", "perspective",
    "perspective-origin", "pitch", "pitch-range", "play-during", "position",
    "presentation-level", "punctuation-trim", "quotes", "region-break-after",
    "region-break-before", "region-break-inside", "region-fragment", "rendering-intent",
    "resize", "rest", "rest-after", "rest-before", "richness", "right", "rotation",
    "rotation-point", "ruby-align", "ruby-overhang", "ruby-position", "ruby-span",
    "shape-image-threshold", "shape-inside", "shape-margin", "shape-outside", "size", "speak",
    "speak-as", "speak-header", "speak-numeral", "speak-punctuation", "speech-rate", "stress",
    "string-set", "tab-size", "table-layout", "target", "target-name", "target-new",
    "target-position", "text-align", "text-align-last", "text-decoration",
    "text-decoration-color", "text-decoration-line", "text-decoration-skip",
    "text-decoration-style", "text-emphasis", "text-emphasis-color", "text-emphasis-position",
    "text-emphasis-style", "text-height", "text-indent", "text-justify", "text-outline",
    "text-overflow", "text-shadow", "text-size-adjust", "text-space-collapse",
    "text-transform", "text-underline-position", "text-wrap", "top", "transform",
    "transform-origin", "transform-style", "transition", "transition-delay",
    "transition-duration", "transition-property", "transition-timing-function",
    "unicode-bidi", "vertical-align", "visibility", "voice-balance", "voice-duration",
    "voice-family", "voice-pitch", "voice-range", "voice-rate", "voice-stress",
    "voice-volume", "volume", "white-space", "widows", "width", "will-change", "word-break",
    "word-spacing", "word-wrap", "z-index", "clip-path", "clip-rule", "mask",
    "enable-background", "filter", "flood-color", "flood-opacity", "lighting-color",
    "stop-color", "stop-opacity", "pointer-events", "color-interpolation",
    "color-interpolation-filters", "color-rendering", "fill", "fill-opacity", "fill-rule",
    "image-rendering", "marker", "marker-end", "marker-mid", "marker-start",
    "shape-rendering", "stroke", "stroke-dasharray", "stroke-dashoffset", "stroke-linecap",
    "stroke-linejoin", "stroke-miterlimit", "stroke-opacity", "stroke-width",
    "text-rendering", "baseline-shift", "dominant-baseline", "glyph-orientation-horizontal",
    "glyph-orientation-vertical", "text-anchor", "writing-mode", "font-smoothing",
    "osx-font-smoothing",
];

#[rustfmt::skip]
pub(super) const NONSTANDARD_PROPERTIES: &[&str] = &[
    "scrollbar-arrow-color", "scrollbar-base-color", "scrollbar-dark-shadow-color",
    "scrollbar-face-color", "scrollbar-highlight-color", "scrollbar-shadow-color",
    "scrollbar-3d-light-color", "scrollbar-track-color", "shape-inside",
    "searchfield-cancel-button", "searchfield-decoration", "searchfield-results-button",
    "searchfield-results-decoration", "zoom",
];

#[rustfmt::skip]
pub(super) const COLORS: &[&str] = &[
    "aliceblue", "antiquewhite", "aqua", "aquamarine", "azure", "beige", "bisque", "black",
    "blanchedalmond", "blue", "blueviolet", "brown", "burlywood", "cadetblue", "chartreuse",
    "chocolate", "coral", "cornflowerblue", "cornsilk", "crimson", "cyan", "darkblue",
    "darkcyan", "darkgoldenrod", "darkgray", "darkgreen", "darkkhaki", "darkmagenta",
    "darkolivegreen", "darkorange", "darkorchid", "darkred", "darksalmon", "darkseagreen",
    "darkslateblue", "darkslategray", "darkturquoise", "darkviolet", "deeppink",
    "deepskyblue", "dimgray", "dodgerblue", "firebrick", "floralwhite", "forestgreen",
    "fuchsia", "gainsboro", "ghostwhite", "gold", "goldenrod", "gray", "grey", "green",
    "greenyellow", "honeydew", "hotpink", "indianred", "indigo", "ivory", "khaki", "lavender",
    "lavenderblush", "lawngreen", "lemonchiffon", "lightblue", "lightcoral", "lightcyan",
    "lightgoldenrodyellow", "lightgray", "lightgreen", "lightpink", "lightsalmon",
    "lightseagreen", "lightskyblue", "lightslategray", "lightsteelblue", "lightyellow",
    "lime", "limegreen", "linen", "magenta", "maroon", "mediumaquamarine", "mediumblue",
    "mediumorchid", "mediumpurple", "mediumseagreen", "mediumslateblue", "mediumspringgreen",
    "mediumturquoise", "mediumvioletred", "midnightblue", "mintcream", "mistyrose",
    "moccasin", "navajowhite", "navy", "oldlace", "olive", "olivedrab", "orange", "orangered",
    "orchid", "palegoldenrod", "palegreen", "paleturquoise", "palevioletred", "papayawhip",
    "peachpuff", "peru", "pink", "plum", "powderblue", "purple", "rebeccapurple", "red",
    "rosybrown", "royalblue", "saddlebrown", "salmon", "sandybrown", "seagreen", "seashell",
    "sienna", "silver", "skyblue", "slateblue", "slategray", "snow", "springgreen",
    "steelblue", "tan", "teal", "thistle", "tomato", "turquoise", "violet", "wheat", "white",
    "whitesmoke", "yellow", "yellowgreen",
];

#[rustfmt::skip]
pub(super) const VALUES: &[&str] = &[
    "above", "absolute", "activeborder", "additive", "activecaption", "afar",
    "after-white-space", "ahead", "alias", "all", "all-scroll", "alphabetic", "alternate",
    "always", "amharic", "amharic-abegede", "antialiased", "appworkspace", "arabic-indic",
    "armenian", "asterisks", "attr", "auto", "avoid", "avoid-column", "avoid-page",
    "avoid-region", "background", "backwards", "baseline", "below", "bidi-override", "binary",
    "bengali", "blink", "block", "block-axis", "bold", "bolder", "border", "border-box",
    "both", "bottom", "break", "break-all", "break-word", "bullets", "button", "buttonface",
    "buttonhighlight", "buttonshadow", "buttontext", "calc", "cambodian", "capitalize",
    "caps-lock-indicator", "caption", "captiontext", "caret", "cell", "center", "checkbox",
    "circle", "cjk-decimal", "cjk-earthly-branch", "cjk-heavenly-stem", "cjk-ideographic",
    "clear", "clip", "close-quote", "col-resize", "collapse", "column", "compact",
    "condensed", "conic-gradient", "contain", "content", "contents", "content-box",
    "context-menu", "continuous", "copy", "counter", "counters", "cover", "crop", "cross",
    "crosshair", "currentcolor", "cursive", "cyclic", "dashed", "decimal",
    "decimal-leading-zero", "default", "default-button", "destination-atop", "destination-in",
    "destination-out", "destination-over", "devanagari", "disc", "discard",
    "disclosure-closed", "disclosure-open", "document", "dot-dash", "dot-dot-dash", "dotted",
    "double", "down", "e-resize", "ease", "ease-in", "ease-in-out", "ease-out", "element",
    "ellipse", "ellipsis", "embed", "end", "ethiopic", "ethiopic-abegede",
    "ethiopic-abegede-am-et", "ethiopic-abegede-gez", "ethiopic-abegede-ti-er",
    "ethiopic-abegede-ti-et", "ethiopic-halehame-aa-er", "ethiopic-halehame-aa-et",
    "ethiopic-halehame-am-et", "ethiopic-halehame-gez", "ethiopic-halehame-om-et",
    "ethiopic-halehame-sid-et", "ethiopic-halehame-so-et", "ethiopic-halehame-ti-er",
    "ethiopic-halehame-ti-et", "ethiopic-halehame-tig", "ethiopic-numeric", "ew-resize",
    "expanded", "extends", "extra-condensed", "extra-expanded", "fantasy", "fast", "fill",
    "fixed", "flat", "flex", "footnotes", "forwards", "from", "geometricPrecision",
    "georgian", "graytext", "groove", "gujarati", "gurmukhi", "hand", "hangul",
    "hangul-consonant", "hebrew", "help", "hidden", "hide", "high", "higher", "highlight",
    "highlighttext", "hiragana", "hiragana-iroha", "horizontal", "hsl", "hsla", "icon",
    "ignore", "inactiveborder", "inactivecaption", "inactivecaptiontext", "infinite",
    "infobackground", "infotext", "inherit", "initial", "inline", "inline-axis",
    "inline-block", "inline-flex", "inline-table", "inset", "inside", "intrinsic", "invert",
    "italic", "japanese-formal", "japanese-informal", "justify", "kannada", "katakana",
    "katakana-iroha", "keep-all", "khmer", "korean-hangul-formal", "korean-hanja-formal",
    "korean-hanja-informal", "landscape", "lao", "large", "larger", "left", "level",
    "lighter", "line-through", "linear", "linear-gradient", "lines", "list-item", "listbox",
    "listitem", "local", "logical", "loud", "lower", "lower-alpha", "lower-armenian",
    "lower-greek", "lower-hexadecimal", "lower-latin", "lower-norwegian", "lower-roman",
    "lowercase", "ltr", "malayalam", "match", "matrix", "matrix3d", "media-play-button",
    "media-slider", "media-sliderthumb", "media-volume-slider", "media-volume-sliderthumb",
    "medium", "menu", "menulist", "menulist-button", "menutext", "message-box", "middle",
    "min-intrinsic", "mix", "mongolian", "monospace", "move", "multiple", "myanmar",
    "n-resize", "narrower", "ne-resize", "nesw-resize", "no-close-quote", "no-drop",
    "no-open-quote", "no-repeat", "none", "normal", "not-allowed", "nowrap", "ns-resize",
    "numbers", "numeric", "nw-resize", "nwse-resize", "oblique", "octal", "open-quote",
    "optimizeLegibility", "optimizeSpeed", "oriya", "oromo", "outset", "outside",
    "outside-shape", "overlay", "overline", "padding", "padding-box", "painted", "page",
    "paused", "persian", "perspective", "plus-darker", "plus-lighter", "pointer", "polygon",
    "portrait", "pre", "pre-line", "pre-wrap", "preserve-3d", "progress", "push-button",
    "radial-gradient", "radio", "read-only", "read-write", "read-write-plaintext-only",
    "rectangle", "region", "relative", "repeat", "repeating-linear-gradient",
    "repeating-radial-gradient", "repeating-conic-gradient", "repeat-x", "repeat-y", "reset",
    "reverse", "rgb", "rgba", "ridge", "right", "rotate", "rotate3d", "rotateX", "rotateY",
    "rotateZ", "round", "row-resize", "rtl", "run-in", "running", "s-resize", "sans-serif",
    "scale", "scale3d", "scaleX", "scaleY", "scaleZ", "scroll", "scrollbar",
    "scroll-position", "se-resize", "searchfield", "searchfield-cancel-button",
    "searchfield-decoration", "searchfield-results-button", "searchfield-results-decoration",
    "semi-condensed", "semi-expanded", "separate", "serif", "show", "sidama",
    "simp-chinese-formal", "simp-chinese-informal", "single", "skew", "skewX", "skewY",
    "skip-white-space", "slide", "slider-horizontal", "slider-vertical",
    "sliderthumb-horizontal", "sliderthumb-vertical", "slow", "small", "small-caps",
    "small-caption", "smaller", "solid", "somali", "source-atop", "source-in", "source-out",
    "source-over", "space", "spell-out", "square", "square-button", "standard", "start",
    "static", "status-bar", "stretch", "stroke", "sub", "subpixel-antialiased", "super",
    "sw-resize", "symbolic", "symbols", "table", "table-caption", "table-cell",
    "table-column", "table-column-group", "table-footer-group", "table-header-group",
    "table-row", "table-row-group", "tamil", "telugu", "text", "text-bottom", "text-top",
    "textarea", "textfield", "thai", "thick", "thin", "threeddarkshadow", "threedface",
    "threedhighlight", "threedlightshadow", "threedshadow", "tibetan", "tigre", "tigrinya-er",
    "tigrinya-er-abegede", "tigrinya-et", "tigrinya-et-abegede", "to", "top",
    "trad-chinese-formal", "trad-chinese-informal", "translate", "translate3d", "translateX",
    "translateY", "translateZ", "transparent", "ultra-condensed", "ultra-expanded",
    "underline", "up", "upper-alpha", "upper-armenian", "upper-greek", "upper-hexadecimal",
    "upper-latin", "upper-norwegian", "upper-roman", "uppercase", "urdu", "url", "var",
    "vertical", "vertical-text", "visible", "visibleFill", "visiblePainted", "visibleStroke",
    "visual", "w-resize", "wait", "wave", "wider", "window", "windowframe", "windowtext",
    "words", "x-large", "x-small", "xor", "xx-large", "xx-small", "bicubic", "optimizespeed",
    "grayscale", "row", "row-reverse", "wrap", "wrap-reverse", "column-reverse", "flex-start",
    "flex-end", "space-between", "space-around", "unset",
];

#[rustfmt::skip]
pub(super) const FONTS: &[&str] = &[
    "font-family", "src", "unicode-range", "font-variant", "font-feature-settings",
    "font-stretch", "font-weight", "font-style",
];

#[rustfmt::skip]
pub(super) const WORD_OPERATORS: &[&str] = &[
    "in", "and", "or", "not", "is not", "is a", "is", "isnt", "defined", "if unless",
];

#[rustfmt::skip]
pub(super) const BLOCK: &[&str] = &[
    "for", "if", "else", "unless", "from", "to",
];

#[rustfmt::skip]
pub(super) const ATOMS: &[&str] = &[
    "null", "true", "false", "href", "title", "type", "not-allowed", "readonly", "disabled",
];

#[rustfmt::skip]
pub(super) const DEFS: &[&str] = &[
    "@font-face", "@keyframes", "@media", "@viewport", "@page", "@host", "@supports",
    "@block", "@css",
];
