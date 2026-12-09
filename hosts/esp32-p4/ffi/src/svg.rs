use alloc::{format, string::String, vec::Vec};

use zeno::{Cap, Fill, Join, Mask, Stroke, Style, Transform};

#[derive(Clone)]
struct Paint {
    fill: bool,
    even_odd: bool,
    stroke: bool,
    width: f32,
    cap: Cap,
    join: Join,
    dashes: Vec<f32>,
    offset: f32,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            fill: true,
            even_odd: false,
            stroke: false,
            width: 1.0,
            cap: Cap::Butt,
            join: Join::Miter,
            dashes: Vec::new(),
            offset: 0.0,
        }
    }
}

struct Shape {
    path: String,
    paint: Paint,
    transform: [f32; 6],
}

pub struct Glyph {
    view: [f32; 4],
    shapes: Vec<Shape>,
}

pub struct Mask8 {
    pub size: u32,
    pub data: Vec<u8>,
}

fn attributes(tag: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let bytes = tag.as_bytes();
    let mut at = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
    while at < bytes.len() {
        while at < bytes.len() && (bytes[at].is_ascii_whitespace() || bytes[at] == b'/') {
            at += 1;
        }
        let start = at;
        while at < bytes.len() && bytes[at] != b'=' && !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let name = &tag[start..at];
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= bytes.len() || bytes[at] != b'=' {
            if name.is_empty() {
                break;
            }
            continue;
        }
        at += 1;
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= bytes.len() || (bytes[at] != b'"' && bytes[at] != b'\'') {
            break;
        }
        let quote = bytes[at];
        at += 1;
        let from = at;
        while at < bytes.len() && bytes[at] != quote {
            at += 1;
        }
        found.push((name, &tag[from..at.min(bytes.len())]));
        at += 1;
    }
    found
}

fn numbers(text: &str) -> Vec<f32> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.trim_end_matches("px").parse().ok())
        .collect()
}

fn number(attributes: &[(&str, &str)], name: &str) -> f32 {
    attributes
        .iter()
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value.trim_end_matches("px").trim().parse().ok())
        .unwrap_or(0.0)
}

fn multiply(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

fn transform_of(text: &str) -> [f32; 6] {
    let mut result = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let values = numbers(&rest[open + 1..open + close]);
        rest = &rest[open + close + 1..];
        let step = match (name, values.as_slice()) {
            ("translate", [x]) => [1.0, 0.0, 0.0, 1.0, *x, 0.0],
            ("translate", [x, y, ..]) => [1.0, 0.0, 0.0, 1.0, *x, *y],
            ("scale", [s]) => [*s, 0.0, 0.0, *s, 0.0, 0.0],
            ("scale", [x, y, ..]) => [*x, 0.0, 0.0, *y, 0.0, 0.0],
            ("rotate", [angle, rest @ ..]) => {
                let (sin, cos) = libm::sincosf(angle.to_radians());
                let turn = [cos, sin, -sin, cos, 0.0, 0.0];
                match rest {
                    [cx, cy, ..] => {
                        let about = multiply([1.0, 0.0, 0.0, 1.0, *cx, *cy], turn);
                        multiply(about, [1.0, 0.0, 0.0, 1.0, -cx, -cy])
                    }
                    _ => turn,
                }
            }
            ("matrix", [a, b, c, d, e, f]) => [*a, *b, *c, *d, *e, *f],
            _ => continue,
        };
        result = multiply(result, step);
    }
    result
}

fn apply(paint: &mut Paint, attributes: &[(&str, &str)]) {
    for (name, value) in attributes {
        let value = value.trim();
        match *name {
            "fill" => paint.fill = value != "none",
            "fill-rule" => paint.even_odd = value == "evenodd",
            "stroke" => paint.stroke = value != "none",
            "stroke-width" => paint.width = value.parse().unwrap_or(paint.width),
            "stroke-linecap" => {
                paint.cap = match value {
                    "round" => Cap::Round,
                    "square" => Cap::Square,
                    _ => Cap::Butt,
                }
            }
            "stroke-linejoin" => {
                paint.join = match value {
                    "round" => Join::Round,
                    "bevel" => Join::Bevel,
                    _ => Join::Miter,
                }
            }
            "stroke-dasharray" => {
                paint.dashes = if value == "none" { Vec::new() } else { numbers(value) };
                if paint.dashes.len() % 2 == 1 {
                    let again = paint.dashes.clone();
                    paint.dashes.extend(again);
                }
            }
            "stroke-dashoffset" => paint.offset = value.parse().unwrap_or(0.0),
            _ => {}
        }
    }
}

// Path data may leave the command letter out when its arguments repeat. This writes every segment out in full.
fn normalised(data: &str) -> String {
    let bytes = data.as_bytes();
    let mut out = String::new();
    let mut at = 0;
    let mut command = b' ';
    let count = |c: u8| match c.to_ascii_lowercase() {
        b'm' | b'l' | b't' => 2,
        b'h' | b'v' => 1,
        b'c' => 6,
        b's' | b'q' => 4,
        b'a' => 7,
        _ => 0,
    };
    let skip = |at: &mut usize| {
        while *at < bytes.len() && (bytes[*at].is_ascii_whitespace() || bytes[*at] == b',') {
            *at += 1;
        }
    };
    let number = |at: &mut usize| -> Option<f32> {
        skip(at);
        let start = *at;
        if *at < bytes.len() && (bytes[*at] == b'-' || bytes[*at] == b'+') {
            *at += 1;
        }
        let mut dot = false;
        while *at < bytes.len() {
            match bytes[*at] {
                b'0'..=b'9' => *at += 1,
                b'.' if !dot => {
                    dot = true;
                    *at += 1;
                }
                b'e' | b'E' => {
                    *at += 1;
                    if *at < bytes.len() && (bytes[*at] == b'-' || bytes[*at] == b'+') {
                        *at += 1;
                    }
                }
                _ => break,
            }
        }
        data[start..*at].parse().ok()
    };
    loop {
        skip(&mut at);
        if at >= bytes.len() {
            break;
        }
        if bytes[at].is_ascii_alphabetic() {
            command = bytes[at];
            at += 1;
            if count(command) == 0 {
                out.push(command as char);
                continue;
            }
        } else if command == b' ' || count(command) == 0 {
            break;
        }
        let mut values = [0f32; 7];
        for index in 0..count(command) {
            let flag = command.to_ascii_lowercase() == b'a' && (index == 3 || index == 4);
            if flag {
                skip(&mut at);
                values[index] = if at < bytes.len() && bytes[at] == b'1' { 1.0 } else { 0.0 };
                at += 1;
            } else {
                let Some(value) = number(&mut at) else {
                    return out;
                };
                values[index] = value;
            }
        }
        out.push(command as char);
        for value in &values[..count(command)] {
            out.push_str(&format!(" {value}"));
        }
        out.push(' ');
        command = match command {
            b'M' => b'L',
            b'm' => b'l',
            other => other,
        };
    }
    out
}

fn rounded(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> String {
    let rx = rx.min(w * 0.5);
    let ry = ry.min(h * 0.5);
    if rx <= 0.0 || ry <= 0.0 {
        return format!("M{x} {y}h{w}v{h}h-{w}z");
    }
    format!(
        "M{} {}h{}a{rx} {ry} 0 0 1 {rx} {ry}v{}a{rx} {ry} 0 0 1 -{rx} {ry}h-{}a{rx} {ry} 0 0 1 -{rx} -{ry}v-{}a{rx} {ry} 0 0 1 {rx} -{ry}z",
        x + rx,
        y,
        w - 2.0 * rx,
        h - 2.0 * ry,
        w - 2.0 * rx,
        h - 2.0 * ry
    )
}

fn points(text: &str, close: bool) -> String {
    let values = numbers(text);
    let mut path = String::new();
    for (index, pair) in values.chunks_exact(2).enumerate() {
        path.push_str(&format!("{}{} {}", if index == 0 { "M" } else { "L" }, pair[0], pair[1]));
    }
    if close {
        path.push('Z');
    }
    path
}

pub fn parse(text: &str) -> Option<Glyph> {
    let mut view = [0.0, 0.0, 0.0, 0.0];
    let mut stack: Vec<Paint> = alloc::vec![Paint::default()];
    let mut transforms: Vec<[f32; 6]> = alloc::vec![[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
    let mut shapes = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        rest = &rest[open..];
        if rest.starts_with("<!--") {
            rest = &rest[rest.find("-->").map_or(rest.len(), |end| end + 3)..];
            continue;
        }
        let close = rest.find('>')?;
        let tag = &rest[1..close];
        rest = &rest[close + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            if name.trim() == "g" && stack.len() > 1 {
                stack.pop();
                transforms.pop();
            }
            continue;
        }
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next()?;
        let list = attributes(tag);
        let self_closing = tag.ends_with('/');
        let mut paint = stack.last()?.clone();
        apply(&mut paint, &list);
        let own = list
            .iter()
            .find(|(key, _)| *key == "transform")
            .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |(_, value)| transform_of(value));
        let placed = multiply(*transforms.last()?, own);
        let path = match name {
            "svg" => {
                if let Some((_, value)) = list.iter().find(|(key, _)| *key == "viewBox") {
                    if let [x, y, w, h] = numbers(value)[..] {
                        view = [x, y, w, h];
                    }
                } else {
                    view = [0.0, 0.0, number(&list, "width"), number(&list, "height")];
                }
                stack.push(paint);
                transforms.push(placed);
                if self_closing {
                    stack.pop();
                    transforms.pop();
                }
                continue;
            }
            "g" => {
                stack.push(paint);
                transforms.push(placed);
                if self_closing {
                    stack.pop();
                    transforms.pop();
                }
                continue;
            }
            "path" => list.iter().find(|(key, _)| *key == "d").map(|(_, value)| normalised(value)),
            "circle" => {
                let (cx, cy, r) = (number(&list, "cx"), number(&list, "cy"), number(&list, "r"));
                Some(format!("M{} {cy}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 -{} 0z", cx - r, 2.0 * r, 2.0 * r))
            }
            "ellipse" => {
                let (cx, cy) = (number(&list, "cx"), number(&list, "cy"));
                let (rx, ry) = (number(&list, "rx"), number(&list, "ry"));
                Some(format!("M{} {cy}a{rx} {ry} 0 1 0 {} 0a{rx} {ry} 0 1 0 -{} 0z", cx - rx, 2.0 * rx, 2.0 * rx))
            }
            "rect" => {
                let rx = number(&list, "rx");
                let ry = if list.iter().any(|(key, _)| *key == "ry") { number(&list, "ry") } else { rx };
                Some(rounded(number(&list, "x"), number(&list, "y"), number(&list, "width"), number(&list, "height"), rx, ry))
            }
            "line" => Some(format!(
                "M{} {}L{} {}",
                number(&list, "x1"),
                number(&list, "y1"),
                number(&list, "x2"),
                number(&list, "y2")
            )),
            "polyline" => list.iter().find(|(key, _)| *key == "points").map(|(_, value)| points(value, false)),
            "polygon" => list.iter().find(|(key, _)| *key == "points").map(|(_, value)| points(value, true)),
            _ => None,
        };
        if let Some(path) = path {
            shapes.push(Shape {
                path,
                paint,
                transform: placed,
            });
        }
    }
    if view[2] <= 0.0 || view[3] <= 0.0 {
        return None;
    }
    Some(Glyph { view, shapes })
}

impl Glyph {
    pub fn render(&self, size: f32) -> Option<Mask8> {
        let pixels = (libm::ceilf(size) as u32).clamp(1, 1024);
        let scale = pixels as f32 / self.view[2].max(self.view[3]);
        let mut out = alloc::vec![0u8; (pixels * pixels) as usize];
        let mut layer = alloc::vec![0u8; (pixels * pixels) as usize];
        let base = Transform::new(scale, 0.0, 0.0, scale, -self.view[0] * scale, -self.view[1] * scale);
        for shape in &self.shapes {
            let [a, b, c, d, e, f] = shape.transform;
            let placed = Transform::new(a, b, c, d, e, f).then(&base);
            let mut passes: Vec<Style> = Vec::new();
            let mut stroke = Stroke::new(shape.paint.width);
            if shape.paint.stroke && shape.paint.width > 0.0 {
                stroke.cap(shape.paint.cap).join(shape.paint.join);
                if !shape.paint.dashes.is_empty() && shape.paint.dashes.iter().sum::<f32>() > 0.0 {
                    stroke.dash(&shape.paint.dashes, shape.paint.offset);
                }
            }
            if shape.paint.fill {
                passes.push(Style::Fill(if shape.paint.even_odd { Fill::EvenOdd } else { Fill::NonZero }));
            }
            if shape.paint.stroke && shape.paint.width > 0.0 {
                passes.push(Style::Stroke(stroke));
            }
            for style in passes {
                layer.fill(0);
                Mask::new(shape.path.as_str())
                    .style(style)
                    .transform(Some(placed))
                    .size(pixels, pixels)
                    .render_into(&mut layer, None);
                for (target, add) in out.iter_mut().zip(&layer) {
                    let (t, s) = (u32::from(*target), u32::from(*add));
                    *target = (t + s - (t * s + 127) / 255) as u8;
                }
            }
        }
        Some(Mask8 { size: pixels, data: out })
    }
}
