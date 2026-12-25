use std::{env, error::Error, f64::consts::FRAC_PI_2, fmt::Write, fs};

const TURN_RADIUS: f64 = 7.0;
const TURN_STEPS: usize = 6;
const BODY_LENGTH: f64 = 92.0;
const BODY_WIDTH: f64 = 12.0;
const TAIL_WIDTH: f64 = 3.0;
const TAPER_LAYERS: usize = 24;
const BODY_COLOR: &str = "#f2542d";
const BAND_SPACING: f64 = 17.0;
const BANDS: [(&str, f64, f64); 2] = [("#fff3d6", -1.5, 7.0), ("#1b1b1f", 0.0, 4.0)];

#[derive(Clone, Copy)]
struct Stop {
    time: f64,
    x: f64,
    y: f64,
}

struct Route {
    path: String,
    length: f64,
    marks: Vec<(f64, f64)>,
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = &text[text.find(start)? + start.len()..];
    Some(&rest[..rest.find(end)?])
}

fn read_stops(svg: &str) -> Result<Vec<Stop>, Box<dyn Error>> {
    let frames = between(svg, "@keyframes s0{", "}}").ok_or("snake keyframes not found")?;
    let mut stops = Vec::new();
    for frame in frames.split('}') {
        let (times, rule) = frame.split_once('{').ok_or("unexpected keyframe")?;
        let (x, y) = between(rule, "translate(", ")")
            .and_then(|point| point.split_once(','))
            .ok_or("unexpected transform")?;
        let x = x.trim_end_matches("px").parse::<f64>()? + 8.0;
        let y = y.trim_end_matches("px").parse::<f64>()? + 8.0;
        for time in times.split(',') {
            let time = time.trim_end_matches('%').parse::<f64>()? / 100.0;
            stops.push(Stop { time, x, y });
        }
    }
    stops.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(stops)
}

fn distance(a: Stop, b: Stop) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn with_previous_lap(stops: &[Stop]) -> Vec<Stop> {
    let mut lead = Vec::new();
    let mut covered = 0.0;
    for pair in stops.windows(2).rev() {
        if covered > BODY_LENGTH + BODY_WIDTH {
            break;
        }
        covered += distance(pair[0], pair[1]);
        lead.push(Stop {
            time: pair[0].time - 1.0,
            ..pair[0]
        });
    }
    lead.reverse();
    lead.extend_from_slice(stops);
    lead.dedup_by(|next, kept| distance(*kept, *next) < 0.01);
    lead
}

fn build_route(stops: &[Stop]) -> Result<Route, Box<dyn Error>> {
    let mut path = format!("M{} {}", stops[0].x, stops[0].y);
    let mut length = 0.0;
    let mut marks = vec![(stops[0].time, 0.0)];
    let mut trimmed = 0.0;
    for corner in stops.windows(3) {
        let (before, after) = (
            distance(corner[0], corner[1]),
            distance(corner[1], corner[2]),
        );
        let enter = (
            (corner[1].x - corner[0].x) / before,
            (corner[1].y - corner[0].y) / before,
        );
        let leave = (
            (corner[2].x - corner[1].x) / after,
            (corner[2].y - corner[1].y) / after,
        );
        let cross = enter.0 * leave.1 - enter.1 * leave.0;
        let radius = if cross.abs() > 0.5 { TURN_RADIUS } else { 0.0 };
        length += before - trimmed - radius;
        let step = FRAC_PI_2 / TURN_STEPS as f64;
        let turn = 2.0 * radius * (step / 2.0).sin() * TURN_STEPS as f64;
        marks.push((corner[1].time, length + turn / 2.0));
        length += turn;
        let steps = if radius > 0.0 { TURN_STEPS } else { 0 };
        for index in 0..=steps {
            let (sin, cos) = (step * index as f64).sin_cos();
            let along = radius * (sin - 1.0);
            let aside = radius * (1.0 - cos);
            let x = corner[1].x + enter.0 * along + leave.0 * aside;
            let y = corner[1].y + enter.1 * along + leave.1 * aside;
            write!(path, "L{x:.3} {y:.3}")?;
        }
        trimmed = radius;
    }
    let end = stops[stops.len() - 1];
    length += distance(stops[stops.len() - 2], end) - trimmed;
    write!(path, "L{} {}", end.x, end.y)?;
    marks.push((1.0, length));
    Ok(Route {
        path,
        length,
        marks,
    })
}

fn draw_snake(route: &Route, duration: &str) -> Result<String, Box<dyn Error>> {
    let first = route
        .marks
        .iter()
        .position(|mark| mark.0 >= 0.0)
        .ok_or("empty route")?;
    let (mut times, mut points, mut offsets) = (Vec::new(), Vec::new(), Vec::new());
    for (time, travelled) in &route.marks[first..] {
        times.push(format!("{time:.4}"));
        points.push(format!("{:.5}", travelled / route.length));
        offsets.push(format!("{:.1}", BODY_LENGTH - travelled));
    }
    let timing = format!(
        "keyTimes=\"{}\" dur=\"{duration}\" repeatCount=\"indefinite\"",
        times.join(";")
    );
    let length = route.length;
    let gap = length + BODY_LENGTH;
    let width_at = |from_tail: f64| {
        TAIL_WIDTH + (BODY_WIDTH - TAIL_WIDTH) * (from_tail / (BODY_LENGTH * 0.6)).min(1.0)
    };

    let mut snake = format!(
        "<defs><path id=\"route\" d=\"{}\"/></defs><g fill=\"none\" stroke-linejoin=\"round\" stroke=\"{}\"><animate attributeName=\"stroke-dashoffset\" values=\"{}\" {timing}/>",
        route.path,
        BODY_COLOR,
        offsets.join(";"),
    );
    for layer in 0..=TAPER_LAYERS {
        let from_tail = BODY_LENGTH * 0.6 * layer as f64 / TAPER_LAYERS as f64;
        write!(
            snake,
            "<use href=\"#route\" stroke-width=\"{:.1}\" stroke-dasharray=\"0 {from_tail:.1} {:.1} {gap:.1}\"/>",
            width_at(from_tail),
            BODY_LENGTH - from_tail,
        )?;
    }
    let mut position = BODY_LENGTH - BAND_SPACING - 4.0;
    while position > 6.0 {
        for (color, shift, size) in BANDS {
            let start = position + shift;
            write!(
                snake,
                "<use href=\"#route\" stroke=\"{color}\" stroke-width=\"{:.1}\" stroke-dasharray=\"0 {start:.1} {size} {gap:.1}\"/>",
                width_at(start),
            )?;
        }
        position -= BAND_SPACING;
    }
    write!(
        snake,
        "</g><g><animateMotion rotate=\"auto\" calcMode=\"linear\" keyPoints=\"{}\" {timing}><mpath href=\"#route\"/></animateMotion>\
         <path d=\"M9 0h6l3-2.5M15 0l3 2.5\" fill=\"none\" stroke=\"#ff4d6d\" stroke-width=\"1.4\" stroke-linecap=\"round\"><animate attributeName=\"opacity\" values=\"0;1;0;1;0;0\" keyTimes=\"0;.1;.2;.3;.4;1\" calcMode=\"discrete\" dur=\"2.4s\" repeatCount=\"indefinite\"/></path>\
         <path d=\"M0-6.2C3-8.8 7-7.5 9.5-4.3C11.5-1.8 11.5 1.8 9.5 4.3C7 7.5 3 8.8 0 6.2A6.2 6.2 0 0 1 0-6.2Z\" fill=\"{}\"/>\
         <g fill=\"#fff\"><circle cx=\"3.5\" cy=\"-4.5\" r=\"2.7\"/><circle cx=\"3.5\" cy=\"4.5\" r=\"2.7\"/></g>\
         <g fill=\"#111\"><circle cx=\"4.4\" cy=\"-4.5\" r=\"1.4\"/><circle cx=\"4.4\" cy=\"4.5\" r=\"1.4\"/></g></g>",
        points.join(";"),
        BODY_COLOR,
    )?;
    Ok(snake)
}

fn restyle(svg: &str) -> Result<String, Box<dyn Error>> {
    let duration = between(svg, ".s{", "}")
        .and_then(|rule| between(rule, "linear ", " infinite"))
        .ok_or("animation duration not found")?;
    let route = build_route(&with_previous_lap(&read_stops(svg)?))?;
    let snake = draw_snake(&route, duration)?;
    let style = svg.find(".s{").ok_or("snake style not found")?;
    let style_end = svg.find("</style>").ok_or("style end not found")?;
    let shapes = svg
        .find("<rect class=\"s s0\"")
        .ok_or("snake shapes not found")?;
    Ok(format!(
        "{}{}{snake}</svg>",
        &svg[..style],
        &svg[style_end..shapes]
    ))
}

fn main() -> Result<(), Box<dyn Error>> {
    for path in env::args().skip(1) {
        let svg = fs::read_to_string(&path)?;
        fs::write(&path, restyle(&svg)?)?;
    }
    Ok(())
}
