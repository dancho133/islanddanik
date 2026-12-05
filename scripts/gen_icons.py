"""Generate Rust vector geometry constants from assets/icons/svg/*.svg."""

from pathlib import Path
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
SVG_DIR = ROOT / "assets" / "icons" / "svg"
OUT_RS = ROOT / "src" / "ui" / "icons_data.rs"

ICON_MAP = [
    ("Play", "play.svg"),
    ("Pause", "pause.svg"),
    ("Prev", "prev.svg"),
    ("Next", "next.svg"),
    ("Volume3", "volume3.svg"),
    ("VolumeMute", "volumemute.svg"),
    ("AirPods", "airpods.svg"),
    ("Headphones", "headphones.svg"),
    ("Mouse", "mouse.svg"),
    ("Keyboard", "keyboard.svg"),
    ("Gamepad", "gamepad.svg"),
    ("Display", "display.svg"),
    ("Sliders", "sliders.svg"),
    ("Shelf", "shelf.svg"),
    ("Pin", "pin.svg"),
    ("Waveform", "waveform.svg"),
    ("Snowflake", "snowflake.svg"),
    ("Palette", "palette.svg"),
    ("CalendarPlus", "calendar_plus.svg"),
]


def fmt_opt_f32(val: float | None) -> str:
    if val is None:
        return "None"
    return f"Some({val:.4f}_f32)"


def attr_any(a: dict[str, str], *keys: str, default: str) -> str:
    for key in keys:
        if key in a:
            return a[key]
    return default


def parse_svg_file(path: Path) -> list[str]:
    tree = ET.parse(path)
    root = tree.getroot()
    root_fill = root.attrib.get("fill", "")
    root_has_fill = root_fill == "currentColor"

    prims: list[str] = []
    for elem in root:
        tag = elem.tag.split("}")[-1]
        a = elem.attrib

        fill_attr = a.get("fill")
        if fill_attr == "none":
            fill_op = None
        elif fill_attr == "currentColor":
            fill_op = float(attr_any(a, "fill-opacity", "fillOpacity", default="1.0"))
        elif fill_attr is None and root_has_fill:
            fill_op = float(attr_any(a, "fill-opacity", "fillOpacity", default="1.0"))
        else:
            fill_op = None

        stroke_attr = a.get("stroke")
        if stroke_attr == "currentColor":
            stroke_op = float(attr_any(a, "stroke-opacity", "strokeOpacity", default="1.0"))
        else:
            stroke_op = None

        stroke_w = float(attr_any(a, "stroke-width", "strokeWidth", default="0.0"))
        round_cap = (
            attr_any(a, "stroke-linecap", "strokeLinecap", default="") == "round"
            or attr_any(a, "stroke-linejoin", "strokeLinejoin", default="") == "round"
        )

        if tag == "path":
            d = a["d"].replace('"', '\\"')
            prims.append(
                f'ShapePrim::Path {{ d: "{d}", fill_opacity: {fmt_opt_f32(fill_op)}, '
                f'stroke_opacity: {fmt_opt_f32(stroke_op)}, stroke_width: {stroke_w:.4f}_f32, '
                f'round: {"true" if round_cap else "false"} }}'
            )
        elif tag == "rect":
            x = float(a.get("x", "0"))
            y = float(a.get("y", "0"))
            w = float(a["width"])
            h = float(a["height"])
            rx = float(a.get("rx", "0"))
            prims.append(
                f"ShapePrim::Rect {{ x: {x:.4f}_f32, y: {y:.4f}_f32, w: {w:.4f}_f32, h: {h:.4f}_f32, "
                f"rx: {rx:.4f}_f32, fill_opacity: {fmt_opt_f32(fill_op)}, "
                f"stroke_opacity: {fmt_opt_f32(stroke_op)}, stroke_width: {stroke_w:.4f}_f32 }}"
            )
        elif tag == "circle":
            cx = float(a["cx"])
            cy = float(a["cy"])
            r = float(a["r"])
            prims.append(
                f"ShapePrim::Circle {{ cx: {cx:.4f}_f32, cy: {cy:.4f}_f32, r: {r:.4f}_f32, "
                f"fill_opacity: {fmt_opt_f32(fill_op)}, stroke_opacity: {fmt_opt_f32(stroke_op)}, "
                f"stroke_width: {stroke_w:.4f}_f32 }}"
            )
        else:
            raise ValueError(f"Unsupported SVG tag <{tag}> in {path}")
    return prims


def chatgpt_rosette_paths() -> list[str]:
    # Authentic OpenAI / ChatGPT 6-petal interwoven hexagonal knot (24x24 viewBox)
    d = "M22.28 9.82 a5.98 5.98 0 0 0 -0.52 -4.91 a6.05 6.05 0 0 0 -6.51 -2.90 a6.07 6.07 0 0 0 -10.27 2.17 a5.98 5.98 0 0 0 -4.00 2.90 a6.05 6.05 0 0 0 0.74 7.10 a5.98 5.98 0 0 0 0.51 4.91 a6.05 6.05 0 0 0 6.51 2.90 a5.98 5.98 0 0 0 4.52 2.01 a6.06 6.06 0 0 0 5.77 -4.21 a5.99 5.99 0 0 0 4.00 -2.90 a6.06 6.06 0 0 0 -0.75 -7.07 Z M13.26 22.43 a4.48 4.48 0 0 1 -2.88 -1.04 l0.14 -0.08 l4.78 -2.76 a0.79 0.79 0 0 0 0.39 -0.68 v-6.74 l2.02 1.17 a0.07 0.07 0 0 1 0.04 0.05 v5.58 a4.50 4.50 0 0 1 -4.49 4.50 Z M3.60 18.30 a4.47 4.47 0 0 1 -0.54 -3.01 l0.14 0.09 l4.78 2.76 a0.77 0.77 0 0 0 0.78 0 l5.84 -3.37 v2.33 a0.08 0.08 0 0 1 -0.03 0.06 L9.74 19.95 a4.50 4.50 0 0 1 -6.14 -1.65 Z M2.34 7.90 a4.49 4.49 0 0 1 2.37 -1.97 V11.60 a0.77 0.77 0 0 0 0.39 0.68 l5.81 3.35 l-2.02 1.17 a0.08 0.08 0 0 1 -0.07 0 l-4.83 -2.79 A4.50 4.50 0 0 1 2.34 7.90 Z M18.94 11.76 L13.10 8.36 L15.12 7.20 a0.08 0.08 0 0 1 0.07 0 l4.83 2.79 a4.49 4.49 0 0 1 -0.68 8.10 v-5.68 a0.79 0.79 0 0 0 -0.40 -0.65 Z M20.95 8.74 l-0.14 -0.09 l-4.77 -2.78 a0.78 0.78 0 0 0 -0.79 0 L9.41 9.23 V6.90 a0.07 0.07 0 0 1 0.03 -0.06 l4.83 -2.79 a4.50 4.50 0 0 1 6.68 4.66 Z M8.31 12.86 l-2.02 -1.16 a0.08 0.08 0 0 1 -0.04 -0.06 V6.07 a4.50 4.50 0 0 1 7.38 -3.45 l-0.14 0.08 l-4.78 2.76 a0.79 0.79 0 0 0 -0.40 0.68 Z M9.41 10.49 l2.60 -1.50 l2.61 1.50 v3.00 l-2.60 1.50 l-2.61 -1.50 Z"
    return [
        f'ShapePrim::Path {{ d: "{d}", fill_opacity: Some(0.9600_f32), stroke_opacity: None, stroke_width: 0.0000_f32, round: false }},',
    ]

def main() -> None:
    lines = [
        "// @generated by scripts/gen_icons.py from assets/icons/svg/*.svg",
        "// Do not edit manually.",
        "",
        "use super::icons::{IconId, ShapePrim};",
        "",
    ]
    overrides = {
        "VolumeMute": [
            'ShapePrim::Path { d: "M9.8 5.6 5.8 9.0H3.2c-.88 0-1.6.72-1.6 1.6v2.8c0 .88.72 1.6 1.6 1.6h2.6l4.0 3.4c.78.64 1.95.08 1.95-.93V6.53c0-1.01-1.17-1.57-1.95-.93Z", fill_opacity: Some(0.6800_f32), stroke_opacity: None, stroke_width: 0.0000_f32, round: false },',
            'ShapePrim::Path { d: "M15.4 9.1 21.0 14.9M21.0 9.1 15.4 14.9", fill_opacity: None, stroke_opacity: Some(0.9800_f32), stroke_width: 2.1500_f32, round: true },',
        ],
        "Shelf": [
            'ShapePrim::Path { d: "M3.25 13.5h4.4c.5 0 .93.31 1.1.78a3.45 3.45 0 0 0 6.5 0c.17-.47.6-.78 1.1-.78h4.4v3.4A3.1 3.1 0 0 1 17.65 20H6.35a3.1 3.1 0 0 1-3.1-3.1v-3.4Z", fill_opacity: Some(0.4600_f32), stroke_opacity: Some(0.8200_f32), stroke_width: 1.2500_f32, round: true },',
            'ShapePrim::Path { d: "M12 4.0v9.5m0 0-3.35-3.35M12 13.5l3.35-3.35", fill_opacity: None, stroke_opacity: Some(1.0000_f32), stroke_width: 2.1000_f32, round: true },',
        ],
        "Keyboard": [
            'ShapePrim::Rect { x: 2.2_f32, y: 5.5_f32, w: 19.6_f32, h: 13.0_f32, rx: 3.0_f32, fill_opacity: Some(0.3800_f32), stroke_opacity: Some(0.9200_f32), stroke_width: 1.6000_f32 },',
            'ShapePrim::Rect { x: 5.2_f32, y: 8.7_f32, w: 2.2_f32, h: 2.0_f32, rx: 0.7_f32, fill_opacity: Some(0.9500_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Rect { x: 8.9_f32, y: 8.7_f32, w: 2.2_f32, h: 2.0_f32, rx: 0.7_f32, fill_opacity: Some(0.9500_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Rect { x: 12.6_f32, y: 8.7_f32, w: 2.2_f32, h: 2.0_f32, rx: 0.7_f32, fill_opacity: Some(0.9500_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Rect { x: 16.3_f32, y: 8.7_f32, w: 2.5_f32, h: 2.0_f32, rx: 0.7_f32, fill_opacity: Some(0.9500_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Rect { x: 7.0_f32, y: 13.2_f32, w: 10.0_f32, h: 2.1_f32, rx: 1.0_f32, fill_opacity: Some(0.9800_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
        ],
    }
    for variant, fname in ICON_MAP:
        prims = overrides.get(variant) or parse_svg_file(SVG_DIR / fname)
        lines.append(f"const ICON_{variant.upper()}: &[ShapePrim] = &[")
        for p in prims:
            lines.append(f"    {p.rstrip(',')},")
        lines.append("];")
        lines.append("")

    # Clean-room v2.0 utility & macOS/SF-matched two-tier 24x24 primitives
    extra_defs = [
        ("SpeakerBase", [
            'ShapePrim::Path { d: "M9.8 5.6 5.8 9.0H3.2c-.88 0-1.6.72-1.6 1.6v2.8c0 .88.72 1.6 1.6 1.6h2.6l4.0 3.4c.78.64 1.95.08 1.95-.93V6.53c0-1.01-1.17-1.57-1.95-.93Z", fill_opacity: Some(1.0000_f32), stroke_opacity: None, stroke_width: 0.0000_f32, round: false },',
        ]),
        ("SpeakerWave1", [
            'ShapePrim::Path { d: "M14.3 9.15a4.1 4.1 0 0 1 0 5.7", fill_opacity: None, stroke_opacity: Some(1.0000_f32), stroke_width: 2.2000_f32, round: true },',
        ]),
        ("SpeakerWave2", [
            'ShapePrim::Path { d: "M16.95 6.85a7.1 7.1 0 0 1 0 10.3", fill_opacity: None, stroke_opacity: Some(1.0000_f32), stroke_width: 2.2000_f32, round: true },',
        ]),
        ("SpeakerWave3", [
            'ShapePrim::Path { d: "M19.55 4.55a10.2 10.2 0 0 1 0 14.9", fill_opacity: None, stroke_opacity: Some(1.0000_f32), stroke_width: 2.2000_f32, round: true },',
        ]),
        ("Timer", [
            'ShapePrim::Circle { cx: 12.0_f32, cy: 13.0_f32, r: 7.75_f32, fill_opacity: Some(0.32_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.9_f32 },',
            'ShapePrim::Path { d: "M9.5 3.25h5M12 13V8.75M12 13l2.8 1.8", fill_opacity: None, stroke_opacity: Some(1.0_f32), stroke_width: 2.05_f32, round: true },',
        ]),
        ("Stopwatch", [
            'ShapePrim::Circle { cx: 12.0_f32, cy: 13.2_f32, r: 7.5_f32, fill_opacity: Some(0.32_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.9_f32 },',
            'ShapePrim::Path { d: "M9.5 3.0h5M12 3.0v2.4M17.6 7.4l1.5-1.5M12 13.2l2.9-2.9", fill_opacity: None, stroke_opacity: Some(1.0_f32), stroke_width: 1.95_f32, round: true },',
        ]),
        ("ChevronUp", [
            'ShapePrim::Path { d: "M6.5 14.5 12 9l5.5 5.5", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 2.25_f32, round: true },',
        ]),
        ("Close", [
            'ShapePrim::Path { d: "M6.75 6.75 17.25 17.25M17.25 6.75 6.75 17.25", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 2.2_f32, round: true },',
        ]),
        ("Home", [
            'ShapePrim::Circle { cx: 12.0_f32, cy: 12.0_f32, r: 8.6_f32, fill_opacity: Some(0.32_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.9_f32 },',
            'ShapePrim::Path { d: "M12 7.2V12l3.4 2.1", fill_opacity: None, stroke_opacity: Some(1.0_f32), stroke_width: 2.15_f32, round: true },',
            'ShapePrim::Circle { cx: 12.0_f32, cy: 12.0_f32, r: 1.15_f32, fill_opacity: Some(1.0_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
        ]),
        ("Notes", [
            'ShapePrim::Rect { x: 4.5_f32, y: 3.5_f32, w: 15.0_f32, h: 17.0_f32, rx: 3.4_f32, fill_opacity: Some(0.34_f32), stroke_opacity: Some(0.95_f32), stroke_width: 1.8_f32 },',
            'ShapePrim::Path { d: "M8.2 8.8h7.6M8.2 12.4h7.6M8.2 16.0h4.8", fill_opacity: None, stroke_opacity: Some(1.0_f32), stroke_width: 1.95_f32, round: true },',
        ]),
        ("Clipboard", [
            'ShapePrim::Rect { x: 5.0_f32, y: 5.2_f32, w: 14.0_f32, h: 15.6_f32, rx: 3.0_f32, fill_opacity: Some(0.34_f32), stroke_opacity: Some(0.95_f32), stroke_width: 1.8_f32 },',
            'ShapePrim::Rect { x: 8.5_f32, y: 3.0_f32, w: 7.0_f32, h: 3.6_f32, rx: 1.4_f32, fill_opacity: Some(1.0_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Path { d: "M8.5 11.5h7M8.5 15.2h5", fill_opacity: None, stroke_opacity: Some(0.95_f32), stroke_width: 1.85_f32, round: true },',
        ]),
        ("Screenshot", [
            'ShapePrim::Path { d: "M4.0 8.2V6.2a2.2 2.2 0 0 1 2.2-2.2h2.0M15.8 4.0h2.0A2.2 2.2 0 0 1 20.0 6.2v2.0M20.0 15.8v2.0a2.2 2.2 0 0 1-2.2 2.2h-2.0M8.2 20.0H6.2A2.2 2.2 0 0 1 4.0 17.8v-2.0", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 1.95_f32, round: true },',
            'ShapePrim::Circle { cx: 12.0_f32, cy: 12.0_f32, r: 3.1_f32, fill_opacity: Some(0.24_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.75_f32 },',
            'ShapePrim::Circle { cx: 16.2_f32, cy: 7.8_f32, r: 0.9_f32, fill_opacity: Some(0.90_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
        ]),
        ("Lock", [
            'ShapePrim::Path { d: "M8.2 10.2V7.8a3.8 3.8 0 0 1 7.6 0v2.4", fill_opacity: None, stroke_opacity: Some(0.90_f32), stroke_width: 2.15_f32, round: true },',
            'ShapePrim::Rect { x: 5.5_f32, y: 10.2_f32, w: 13.0_f32, h: 10.0_f32, rx: 3.0_f32, fill_opacity: Some(0.95_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
        ]),
        ("Unlock", [
            'ShapePrim::Path { d: "M8.2 10.2V7.6a3.8 3.8 0 0 1 7.3-1.4", fill_opacity: None, stroke_opacity: Some(0.85_f32), stroke_width: 2.15_f32, round: true },',
            'ShapePrim::Rect { x: 5.5_f32, y: 10.2_f32, w: 13.0_f32, h: 10.0_f32, rx: 3.0_f32, fill_opacity: Some(0.55_f32), stroke_opacity: Some(0.95_f32), stroke_width: 1.65_f32 },',
        ]),
        ("Gemini", [
            'ShapePrim::Path { d: "M12 2.2C12.75 7.9 16.1 11.25 21.8 12C16.1 12.75 12.75 16.1 12 21.8C11.25 16.1 7.9 12.75 2.2 12C7.9 11.25 11.25 7.9 12 2.2Z", fill_opacity: Some(0.98_f32), stroke_opacity: None, stroke_width: 0.0_f32, round: false },',
        ]),
        ("ChatGpt", chatgpt_rosette_paths()),
        ("Whatsapp", [
            'ShapePrim::Path { d: "M12.0 2.5a9.4 9.4 0 0 0-8.1 14.18L2.6 21.4l4.86-1.26A9.4 9.4 0 1 0 12.0 2.5Z", fill_opacity: Some(0.18_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.75_f32, round: true },',
            'ShapePrim::Path { d: "M8.65 8.15c.35-.35.9-.35 1.25 0l1.15 1.15c.3.3.35.75.1 1.1l-.55.75c.65 1.15 1.6 2.1 2.75 2.75l.75-.55c.35-.25.8-.2 1.1.1l1.15 1.15c.35.35.35.9 0 1.25-.7.7-1.75.9-2.65.5-2.4-.95-4.35-2.9-5.3-5.3-.4-.9-.2-1.95.5-2.65Z", fill_opacity: Some(0.96_f32), stroke_opacity: None, stroke_width: 0.0_f32, round: true },',
        ]),
        ("Spotify", [
            'ShapePrim::Circle { cx: 12.0_f32, cy: 12.0_f32, r: 9.4_f32, fill_opacity: Some(0.20_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.75_f32 },',
            'ShapePrim::Path { d: "M6.9 9.55c3.55-1.15 7.45-.85 10.45.95", fill_opacity: None, stroke_opacity: Some(0.98_f32), stroke_width: 2.05_f32, round: true },',
            'ShapePrim::Path { d: "M7.65 12.65c2.9-.9 6.05-.65 8.5.85", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 1.75_f32, round: true },',
            'ShapePrim::Path { d: "M8.45 15.55c2.15-.65 4.45-.45 6.3.65", fill_opacity: None, stroke_opacity: Some(0.94_f32), stroke_width: 1.50_f32, round: true },',
        ]),
        ("Everything", [
            'ShapePrim::Circle { cx: 10.5_f32, cy: 10.5_f32, r: 6.2_f32, fill_opacity: Some(0.22_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.90_f32 },',
            'ShapePrim::Path { d: "M15.1 15.1 20.2 20.2M8.0 8.5a3.5 3.5 0 0 1 3.2-1.4", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 2.00_f32, round: true },',
        ]),
        ("Google", [
            'ShapePrim::Path { d: "M20.4 12.3h-8.2v2.8h4.7a4.6 4.6 0 1 1-1.7-5.4l2.1-2.1A8.0 8.0 0 1 0 20.4 12.3Z", fill_opacity: Some(0.96_f32), stroke_opacity: None, stroke_width: 0.0_f32, round: true },',
        ]),
        ("TaskMgr", [
            'ShapePrim::Rect { x: 3.2_f32, y: 4.2_f32, w: 17.6_f32, h: 15.6_f32, rx: 3.4_f32, fill_opacity: Some(0.20_f32), stroke_opacity: Some(0.94_f32), stroke_width: 1.70_f32 },',
            'ShapePrim::Path { d: "M5.6 13.0h2.9l1.9-4.8 2.4 7.6 1.8-2.8h3.8", fill_opacity: None, stroke_opacity: Some(0.98_f32), stroke_width: 1.85_f32, round: true },',
        ]),
        ("Calendar", [
            'ShapePrim::Rect { x: 3.5_f32, y: 4.5_f32, w: 17.0_f32, h: 16.0_f32, rx: 3.2_f32, fill_opacity: Some(0.20_f32), stroke_opacity: Some(0.94_f32), stroke_width: 1.70_f32 },',
            'ShapePrim::Path { d: "M3.5 9.2h17.0M8.2 3.0v3.0M15.8 3.0v3.0", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 1.80_f32, round: true },',
        ]),
        ("ChevronLeft", [
            'ShapePrim::Path { d: "M14.5 6.5 9.0 12.0 14.5 17.5", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 2.15_f32, round: true },',
        ]),
        ("ChevronRight", [
            'ShapePrim::Path { d: "M9.5 6.5 15.0 12.0 9.5 17.5", fill_opacity: None, stroke_opacity: Some(0.96_f32), stroke_width: 2.15_f32, round: true },',
        ]),
        ("Apps", [
            'ShapePrim::Rect { x: 3.8_f32, y: 3.8_f32, w: 7.2_f32, h: 7.2_f32, rx: 2.2_f32, fill_opacity: Some(1.0_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Rect { x: 13.0_f32, y: 3.8_f32, w: 7.2_f32, h: 7.2_f32, rx: 2.2_f32, fill_opacity: Some(0.55_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Rect { x: 3.8_f32, y: 13.0_f32, w: 7.2_f32, h: 7.2_f32, rx: 2.2_f32, fill_opacity: Some(0.55_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Rect { x: 13.0_f32, y: 13.0_f32, w: 7.2_f32, h: 7.2_f32, rx: 2.2_f32, fill_opacity: Some(1.0_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
        ]),
        ("Plus", [
            'ShapePrim::Path { d: "M12 5.5v13M5.5 12h13", fill_opacity: None, stroke_opacity: Some(1.0_f32), stroke_width: 2.2_f32, round: true },',
        ]),
        ("Check", [
            'ShapePrim::Path { d: "M5.5 12.5 10 17l8.5-9.5", fill_opacity: None, stroke_opacity: Some(1.0_f32), stroke_width: 2.25_f32, round: true },',
        ]),
        ("Dismiss", [
            'ShapePrim::Circle { cx: 12.0_f32, cy: 12.0_f32, r: 9.0_f32, fill_opacity: Some(0.24_f32), stroke_opacity: None, stroke_width: 0.0_f32 },',
            'ShapePrim::Path { d: "M8.8 8.8 15.2 15.2M15.2 8.8 8.8 15.2", fill_opacity: None, stroke_opacity: Some(0.95_f32), stroke_width: 2.0_f32, round: true },',
        ]),
        ("Bell", [
            'ShapePrim::Path { d: "M12 3.2a5.2 5.2 0 0 0-5.2 5.2v3.3c0 .9-.35 1.75-.95 2.4L4.7 15.3c-.45.5-.1 1.3.58 1.3h13.44c.68 0 1.03-.8.58-1.3l-1.15-1.2c-.6-.65-.95-1.5-.95-2.4V8.4A5.2 5.2 0 0 0 12 3.2Z", fill_opacity: Some(0.36_f32), stroke_opacity: Some(0.96_f32), stroke_width: 1.75_f32, round: true },',
            'ShapePrim::Path { d: "M9.8 18.2a2.4 2.4 0 0 0 4.4 0", fill_opacity: None, stroke_opacity: Some(0.98_f32), stroke_width: 2.0_f32, round: true },',
        ]),
    ]

    for name, prim_lines in extra_defs:
        lines.append(f"const ICON_{name.upper()}: &[ShapePrim] = &[")
        for pl in prim_lines:
            lines.append(f"    {pl}")
        lines.append("];")
        lines.append("")

    lines.extend([
        "pub fn icon_shapes(id: IconId) -> &'static [ShapePrim] {",
        "    match id {",
    ])
    for variant, _ in ICON_MAP:
        lines.append(f"        IconId::{variant} => ICON_{variant.upper()},")
    for name, _ in extra_defs:
        lines.append(f"        IconId::{name} => ICON_{name.upper()},")
    lines.extend([
        "    }",
        "}",
        "",
    ])

    OUT_RS.parent.mkdir(parents=True, exist_ok=True)
    OUT_RS.write_text("\n".join(lines), encoding="utf-8")
    print(f"Generated {OUT_RS} ({len(ICON_MAP) + len(extra_defs)} icons)")


if __name__ == "__main__":
    main()
