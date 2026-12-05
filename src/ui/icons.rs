/// Canonical 24x24 two-tier hierarchical vector icon identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    Play,
    Pause,
    Prev,
    Next,
    Volume3,
    VolumeMute,
    SpeakerBase,
    SpeakerWave1,
    SpeakerWave2,
    SpeakerWave3,
    AirPods,
    Headphones,
    Mouse,
    Keyboard,
    Gamepad,
    Display,
    Sliders,
    Shelf,
    Pin,
    Waveform,
    Timer,
    Stopwatch,
    ChevronUp,
    Close,
    Home,
    Notes,
    Clipboard,
    Screenshot,
    Lock,
    Unlock,
    Gemini,
    ChatGpt,
    Whatsapp,
    Spotify,
    Everything,
    Google,
    TaskMgr,
    Calendar,
    ChevronLeft,
    ChevronRight,
    Apps,
    Plus,
    Check,
    Dismiss,
    Bell,
    Snowflake,
    Palette,
    CalendarPlus,
}

impl IconId {
    pub const ALL: &'static [IconId] = &[
        IconId::Play,
        IconId::Pause,
        IconId::Prev,
        IconId::Next,
        IconId::Volume3,
        IconId::VolumeMute,
        IconId::SpeakerBase,
        IconId::SpeakerWave1,
        IconId::SpeakerWave2,
        IconId::SpeakerWave3,
        IconId::AirPods,
        IconId::Headphones,
        IconId::Mouse,
        IconId::Keyboard,
        IconId::Gamepad,
        IconId::Display,
        IconId::Sliders,
        IconId::Shelf,
        IconId::Pin,
        IconId::Waveform,
        IconId::Timer,
        IconId::Stopwatch,
        IconId::ChevronUp,
        IconId::Close,
        IconId::Home,
        IconId::Notes,
        IconId::Clipboard,
        IconId::Screenshot,
        IconId::Lock,
        IconId::Unlock,
        IconId::Gemini,
        IconId::ChatGpt,
        IconId::Whatsapp,
        IconId::Spotify,
        IconId::Everything,
        IconId::Google,
        IconId::TaskMgr,
        IconId::Calendar,
        IconId::ChevronLeft,
        IconId::ChevronRight,
        IconId::Apps,
        IconId::Plus,
        IconId::Check,
        IconId::Dismiss,
        IconId::Bell,
        IconId::Snowflake,
        IconId::Palette,
        IconId::CalendarPlus,
    ];
}

/// Maps stable QuickApp identifiers to unified monochrome 24x24 vector emblems.
pub fn quick_app_icon_id(id: &str) -> IconId {
    match id {
        "everything" => IconId::Everything,
        "google" => IconId::Google,
        "gemini" => IconId::Gemini,
        "chatgpt" => IconId::ChatGpt,
        "zapfast" => IconId::Whatsapp,
        "spotifast" => IconId::Spotify,
        "taskmgr" => IconId::TaskMgr,
        "screenshot" => IconId::Screenshot,
        _ => IconId::Apps,
    }
}

/// Static primitive emitted by `scripts/gen_icons.py` in a 24x24 coordinate space.
#[derive(Debug, Clone, Copy)]
pub enum ShapePrim {
    Path {
        d: &'static str,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
        round: bool,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        fill_opacity: Option<f32>,
        stroke_opacity: Option<f32>,
        stroke_width: f32,
    },
}

/// Flattened Direct2D-ready vector command (all arcs converted to cubic Beziers, all relative ops resolved).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x: f32,
        y: f32,
    },
    Close,
}

struct PathCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_sep(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_sep();
        self.bytes.get(self.pos).copied()
    }

    fn peek_is_number_start(&mut self) -> bool {
        matches!(
            self.peek(),
            Some(b'0'..=b'9' | b'+' | b'-' | b'.')
        )
    }

    fn next_cmd(&mut self) -> Option<u8> {
        self.skip_sep();
        let b = *self.bytes.get(self.pos)?;
        if b.is_ascii_alphabetic() {
            self.pos += 1;
            Some(b)
        } else {
            None
        }
    }

    fn next_flag(&mut self) -> Result<bool, String> {
        self.skip_sep();
        match self.bytes.get(self.pos).copied() {
            Some(b'0') => {
                self.pos += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Ok(true)
            }
            other => Err(format!("expected SVG arc flag 0/1 at byte {}, got {:?}", self.pos, other.map(char::from))),
        }
    }

    fn next_f32(&mut self) -> Result<f32, String> {
        self.skip_sep();
        let start = self.pos;
        if self.pos >= self.bytes.len() {
            return Err(format!("unexpected end of path expecting number at byte {}", self.pos));
        }
        if matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            saw_digit = true;
            self.pos += 1;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            return Err(format!("invalid number in SVG path at byte {}", start));
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            let exp_pos = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let mut exp_digits = false;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                exp_digits = true;
                self.pos += 1;
            }
            if !exp_digits {
                self.pos = exp_pos;
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| format!("utf8 error: {}", e))?;
        let val: f32 = slice
            .parse()
            .map_err(|e| format!("failed to parse float {:?}: {}", slice, e))?;
        if !val.is_finite() {
            return Err(format!("non-finite float {:?} in SVG path", slice));
        }
        Ok(val)
    }
}

fn push_quad_as_cubic(cmds: &mut Vec<PathCmd>, x0: f32, y0: f32, qx: f32, qy: f32, x: f32, y: f32) {
    cmds.push(PathCmd::CubicTo {
        x1: x0 + (2.0 / 3.0) * (qx - x0),
        y1: y0 + (2.0 / 3.0) * (qy - y0),
        x2: x + (2.0 / 3.0) * (qx - x),
        y2: y + (2.0 / 3.0) * (qy - y),
        x,
        y,
    });
}

/// Converts W3C SVG elliptical arc `(x0, y0) -> (x, y)` into 1..=4 cubic Bezier segments.
#[allow(clippy::too_many_arguments)]
fn push_arc_as_cubics(
    cmds: &mut Vec<PathCmd>,
    x0: f32,
    y0: f32,
    rx_in: f32,
    ry_in: f32,
    x_rot_deg: f32,
    large_arc: bool,
    sweep: bool,
    x: f32,
    y: f32,
) {
    if (x - x0).abs() < 1e-6 && (y - y0).abs() < 1e-6 {
        return;
    }
    let mut rx = rx_in.abs() as f64;
    let mut ry = ry_in.abs() as f64;
    if rx < 1e-6 || ry < 1e-6 {
        cmds.push(PathCmd::LineTo(x, y));
        return;
    }

    let phi = (x_rot_deg as f64).to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = ((x0 as f64) - (x as f64)) * 0.5;
    let dy2 = ((y0 as f64) - (y as f64)) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let denom = rx2 * y1p2 + ry2 * x1p2;
    let factor = if denom > 1e-12 {
        let num = (rx2 * ry2 - denom).max(0.0);
        let root = (num / denom).sqrt();
        if large_arc == sweep { -root } else { root }
    } else {
        0.0
    };

    let cxp = factor * (rx * y1p / ry);
    let cyp = factor * (-ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + ((x0 as f64) + (x as f64)) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + ((y0 as f64) + (y as f64)) * 0.5;

    let vec_angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        let cos_t = if len > 1e-12 { (dot / len).clamp(-1.0, 1.0) } else { 1.0 };
        let ang = cos_t.acos();
        if ux * vy - uy * vx < 0.0 { -ang } else { ang }
    };

    let vx1 = (x1p - cxp) / rx;
    let vy1 = (y1p - cyp) / ry;
    let vx2 = (-x1p - cxp) / rx;
    let vy2 = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, vx1, vy1);
    let mut dtheta = vec_angle(vx1, vy1, vx2, vy2);
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f64::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f64::consts::TAU;
    }

    let segments = (dtheta.abs() / std::f64::consts::FRAC_PI_2).ceil().clamp(1.0, 4.0) as usize;
    let delta = dtheta / (segments as f64);
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    let map_pt = |px: f64, py: f64| -> (f32, f32) {
        (
            (cos_phi * (rx * px) - sin_phi * (ry * py) + cx) as f32,
            (sin_phi * (rx * px) + cos_phi * (ry * py) + cy) as f32,
        )
    };

    for i in 0..segments {
        let t1 = theta1 + (i as f64) * delta;
        let t2 = if i + 1 == segments { theta1 + dtheta } else { theta1 + ((i + 1) as f64) * delta };
        let (s1, c1) = t1.sin_cos();
        let (s2, c2) = t2.sin_cos();
        let (x1, y1) = map_pt(c1 - alpha * s1, s1 + alpha * c1);
        let (x2, y2) = map_pt(c2 + alpha * s2, s2 - alpha * c2);
        let (ex, ey) = if i + 1 == segments { (x, y) } else { map_pt(c2, s2) };
        cmds.push(PathCmd::CubicTo { x1, y1, x2, y2, x: ex, y: ey });
    }
}

/// Parses an SVG path `d` string into absolute `PathCmd` commands for Direct2D `ID2D1PathGeometry`.
pub fn parse_svg_path(d: &str) -> Result<Vec<PathCmd>, String> {
    let mut cur = PathCursor::new(d);
    let mut cmds = Vec::new();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    let mut last_cubic_ctrl: Option<(f32, f32)> = None;
    let mut last_quad_ctrl: Option<(f32, f32)> = None;

    while let Some(op) = cur.next_cmd() {
        let mut active_op = op;
        loop {
            match active_op {
                b'M' | b'm' => {
                    let x = cur.next_f32()?;
                    let y = cur.next_f32()?;
                    let (nx, ny) = if active_op == b'm' { (cx + x, cy + y) } else { (x, y) };
                    cmds.push(PathCmd::MoveTo(nx, ny));
                    cx = nx;
                    cy = ny;
                    sx = nx;
                    sy = ny;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                    active_op = if active_op == b'm' { b'l' } else { b'L' };
                }
                b'L' | b'l' => {
                    let x = cur.next_f32()?;
                    let y = cur.next_f32()?;
                    let (nx, ny) = if active_op == b'l' { (cx + x, cy + y) } else { (x, y) };
                    cmds.push(PathCmd::LineTo(nx, ny));
                    cx = nx;
                    cy = ny;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                }
                b'H' | b'h' => {
                    let x = cur.next_f32()?;
                    let nx = if active_op == b'h' { cx + x } else { x };
                    cmds.push(PathCmd::LineTo(nx, cy));
                    cx = nx;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                }
                b'V' | b'v' => {
                    let y = cur.next_f32()?;
                    let ny = if active_op == b'v' { cy + y } else { y };
                    cmds.push(PathCmd::LineTo(cx, ny));
                    cy = ny;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                }
                b'C' | b'c' => {
                    let rel = active_op == b'c';
                    let (x1, y1) = (cur.next_f32()?, cur.next_f32()?);
                    let (x2, y2) = (cur.next_f32()?, cur.next_f32()?);
                    let (x, y) = (cur.next_f32()?, cur.next_f32()?);
                    let (ax1, ay1, ax2, ay2, ax, ay) = if rel {
                        (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x1, y1, x2, y2, x, y)
                    };
                    cmds.push(PathCmd::CubicTo { x1: ax1, y1: ay1, x2: ax2, y2: ay2, x: ax, y: ay });
                    last_cubic_ctrl = Some((ax2, ay2));
                    last_quad_ctrl = None;
                    cx = ax;
                    cy = ay;
                }
                b'S' | b's' => {
                    let rel = active_op == b's';
                    let (x2, y2) = (cur.next_f32()?, cur.next_f32()?);
                    let (x, y) = (cur.next_f32()?, cur.next_f32()?);
                    let (ax1, ay1) = match last_cubic_ctrl {
                        Some((px, py)) => (2.0 * cx - px, 2.0 * cy - py),
                        None => (cx, cy),
                    };
                    let (ax2, ay2, ax, ay) = if rel {
                        (cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x2, y2, x, y)
                    };
                    cmds.push(PathCmd::CubicTo { x1: ax1, y1: ay1, x2: ax2, y2: ay2, x: ax, y: ay });
                    last_cubic_ctrl = Some((ax2, ay2));
                    last_quad_ctrl = None;
                    cx = ax;
                    cy = ay;
                }
                b'Q' | b'q' => {
                    let rel = active_op == b'q';
                    let (qx, qy) = (cur.next_f32()?, cur.next_f32()?);
                    let (x, y) = (cur.next_f32()?, cur.next_f32()?);
                    let (aqx, aqy, ax, ay) = if rel {
                        (cx + qx, cy + qy, cx + x, cy + y)
                    } else {
                        (qx, qy, x, y)
                    };
                    push_quad_as_cubic(&mut cmds, cx, cy, aqx, aqy, ax, ay);
                    last_quad_ctrl = Some((aqx, aqy));
                    last_cubic_ctrl = None;
                    cx = ax;
                    cy = ay;
                }
                b'T' | b't' => {
                    let rel = active_op == b't';
                    let (x, y) = (cur.next_f32()?, cur.next_f32()?);
                    let (aqx, aqy) = match last_quad_ctrl {
                        Some((px, py)) => (2.0 * cx - px, 2.0 * cy - py),
                        None => (cx, cy),
                    };
                    let (ax, ay) = if rel { (cx + x, cy + y) } else { (x, y) };
                    push_quad_as_cubic(&mut cmds, cx, cy, aqx, aqy, ax, ay);
                    last_quad_ctrl = Some((aqx, aqy));
                    last_cubic_ctrl = None;
                    cx = ax;
                    cy = ay;
                }
                b'A' | b'a' => {
                    let rel = active_op == b'a';
                    let rx = cur.next_f32()?;
                    let ry = cur.next_f32()?;
                    let x_rot = cur.next_f32()?;
                    let large_arc = cur.next_flag()?;
                    let sweep = cur.next_flag()?;
                    let (x, y) = (cur.next_f32()?, cur.next_f32()?);
                    let (ax, ay) = if rel { (cx + x, cy + y) } else { (x, y) };
                    push_arc_as_cubics(&mut cmds, cx, cy, rx, ry, x_rot, large_arc, sweep, ax, ay);
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                    cx = ax;
                    cy = ay;
                }
                b'Z' | b'z' => {
                    cmds.push(PathCmd::Close);
                    cx = sx;
                    cy = sy;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                    break;
                }
                other => return Err(format!("unsupported SVG path command '{}'", other as char)),
            }

            if !cur.peek_is_number_start() {
                break;
            }
        }
    }

    if let Some(b) = cur.peek() {
        return Err(format!("trailing unparsed SVG path token '{}'", b as char));
    }
    Ok(cmds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::icons_data::icon_shapes;

    #[test]
    fn all_icons_parse_without_error_or_nan() {
        assert_eq!(IconId::ALL.len(), 48);
        for &id in IconId::ALL {
            let shapes = icon_shapes(id);
            assert!(!shapes.is_empty(), "icon {:?} has no shapes", id);
            for (idx, prim) in shapes.iter().enumerate() {
                if let ShapePrim::Path { d, .. } = prim {
                    let cmds = parse_svg_path(d)
                        .unwrap_or_else(|e| panic!("icon {:?} shape {} failed: {}", id, idx, e));
                    assert!(!cmds.is_empty(), "icon {:?} shape {} produced empty cmds", id, idx);
                    for cmd in cmds {
                        match cmd {
                            PathCmd::MoveTo(x, y) | PathCmd::LineTo(x, y) => {
                                assert!(x.is_finite() && y.is_finite(), "non-finite point in {:?}", id);
                                assert!((-4.0..=28.0).contains(&x) && (-4.0..=28.0).contains(&y),
                                    "out-of-bounds ({}, {}) in {:?}", x, y, id);
                            }
                            PathCmd::CubicTo { x1, y1, x2, y2, x, y } => {
                                for v in [x1, y1, x2, y2, x, y] {
                                    assert!(v.is_finite(), "non-finite cubic value in {:?}", id);
                                    assert!((-8.0..=32.0).contains(&v), "out-of-bounds {} in {:?}", v, id);
                                }
                            }
                            PathCmd::Close => {}
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn compact_arc_flags_and_subpath_relative_commands_parse_correctly() {
        let cmds = parse_svg_path("M10 10a4 4 0 014 4m-2-2.5.5-.5").expect("compact SVG should parse");
        assert!(matches!(cmds.first(), Some(PathCmd::MoveTo(x, y)) if (*x - 10.0).abs() < 1e-4 && (*y - 10.0).abs() < 1e-4));
        // Arc from (10,10) radius 4 sweeps to (14,14) via CubicTo
        assert!(cmds.iter().any(|c| matches!(c, PathCmd::CubicTo { x, y, .. } if (*x - 14.0).abs() < 1e-3 && (*y - 14.0).abs() < 1e-3)));
        // Relative MoveTo (14-2, 14-2.5) = (12, 11.5), then LineTo (+0.5, -0.5) = (12.5, 11.0)
        assert!(cmds.iter().any(|c| matches!(c, PathCmd::LineTo(x, y) if (*x - 12.5).abs() < 1e-3 && (*y - 11.0).abs() < 1e-3)));
    }

    #[test]
    fn brand_vector_icons_and_quick_app_mapping_complete() {
        for (app_id, expected) in [
            ("everything", IconId::Everything),
            ("google", IconId::Google),
            ("gemini", IconId::Gemini),
            ("chatgpt", IconId::ChatGpt),
            ("zapfast", IconId::Whatsapp),
            ("spotifast", IconId::Spotify),
            ("taskmgr", IconId::TaskMgr),
            ("screenshot", IconId::Screenshot),
        ] {
            assert_eq!(quick_app_icon_id(app_id), expected);
            assert!(!icon_shapes(expected).is_empty(), "empty shapes for {app_id}");
        }
    }
}
