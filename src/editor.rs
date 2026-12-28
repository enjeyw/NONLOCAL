use crate::code_input::CodeInput;
use crate::controller::Language;
use crate::{GREEN, MUTED, RED, controller, sim::Combat};
use bevy_egui::egui::{self, Color32, Key, Modifiers, RichText};

pub struct Editor {
    trace: crate::interaction_log::InteractionLog,
    traced_source: String,
    traced_state: String,
    input: CodeInput,
    pub source: String,
    deployed: String,
    language: Language,
    drafts: [String; 2],
    message: String,
    cursor: usize,
    completions: bool,
    selected: usize,
    find_open: bool,
    query: String,
    focus_find: bool,
}
impl Default for Editor {
    fn default() -> Self {
        let language = std::env::var_os("CIC_DRAFT_PATH")
            .and_then(|p| {
                std::fs::read_to_string(std::path::PathBuf::from(p).with_extension("language")).ok()
            })
            .filter(|s| s == "Scheme")
            .map_or(Language::Python, |_| Language::Scheme);
        let drafts = [Language::Python, Language::Scheme].map(|lang| {
            std::env::var_os("CIC_DRAFT_PATH")
                .and_then(|p| {
                    std::fs::read_to_string(
                        std::path::PathBuf::from(p).with_extension(lang.extension()),
                    )
                    .ok()
                })
                .unwrap_or_else(|| lang.starter().into())
        });
        let source = drafts[language as usize].clone();
        Self {
            trace: Default::default(),
            traced_source: String::new(),
            traced_state: String::new(),
            input: CodeInput::for_language(&source, language),
            language,
            drafts,
            source,
            deployed: controller::STARTER.into(),
            message: "Starter controller active".into(),
            cursor: 0,
            completions: false,
            selected: 0,
            find_open: false,
            query: String::new(),
            focus_find: false,
        }
    }
}
fn byte_index(s: &str, char_index: usize) -> usize {
    s.char_indices().nth(char_index).map_or(s.len(), |(i, _)| i)
}
fn line_bounds(source: &str, cursor: usize) -> (usize, usize, usize) {
    let cursor = byte_index(source, cursor);
    let start = source[..cursor].rfind('\n').map_or(0, |i| i + 1);
    let end = source[cursor..]
        .find('\n')
        .map_or(source.len(), |i| cursor + i);
    (start, cursor, end)
}
#[derive(Clone, Debug)]
struct Completion {
    name: String,
    detail: String,
    start: usize,
    end: usize,
}
impl Completion {
    // Semantic categories for the game API; colours also have text labels.
    fn appearance(&self) -> (&'static str, Color32) {
        if self.detail.starts_with("Variable") {
            return ("var", Color32::from_rgb(130, 198, 255));
        }
        let (kind, color) = match self.name.as_str() {
            "id" | "bay" => ("int", [130, 198, 255]),
            "distance" | "relative_bearing" | "heading" | "energy" | "capacity" | "power" | "shot_cost" | "pi" | "tau" | "e" | "inf"
            | "nan" => ("float", [130, 198, 255]),
            "success" | "True" | "False" => ("bool", [222, 166, 255]),
            "math" => ("module", [104, 235, 181]),
            "targets" | "bays" => ("list", [104, 235, 181]),
            "ship" | "weapons" | "reactor" | "capacitor" | "pulse_laser" | "bay_1" | "bay_2"
            | "bay_3" | "weapon" => ("obj", [104, 235, 181]),
            "define" | "lambda" | "let" => ("kw", [255, 171, 112]),
            _ => ("fn", [244, 200, 113]),
        };
        (kind, Color32::from_rgb(color[0], color[1], color[2]))
    }
}

fn completion_rows(ui: &mut egui::Ui, choices: &[Completion], selected: usize) -> Option<usize> {
    let mut accepted = None;
    let width = ui.available_width();
    let split = (width * 0.48).max(185.0).min(width - 150.0);
    let header = ui
        .allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover())
        .0;
    let painter = ui.painter();
    painter.text(
        header.left_top() + egui::vec2(8.0, 0.0),
        egui::Align2::LEFT_TOP,
        format!("SUGGESTIONS · {}", choices.len()),
        egui::FontId::monospace(10.0),
        MUTED,
    );
    painter.text(
        header.left_top() + egui::vec2(split + 12.0, 0.0),
        egui::Align2::LEFT_TOP,
        "SELECTED DETAIL",
        egui::FontId::monospace(10.0),
        MUTED,
    );
    let key = (
        selected,
        choices
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join("|"),
    );
    let id = ui.id().with("completion_selection");
    let reveal = ui.data_mut(|data| {
        let changed = data.get_temp::<(usize, String)>(id).as_ref() != Some(&key);
        data.insert_temp(id, key);
        changed
    });
    let (body, _) = ui.allocate_exact_size(egui::vec2(width, 96.0), egui::Sense::hover());
    let left = egui::Rect::from_min_max(body.min, egui::pos2(body.left() + split, body.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(left.right(), body.top()), body.max);
    let outline = egui::Stroke::new(1.0_f32, Color32::from_rgb(54, 110, 99));
    let painter = ui.painter();
    painter.rect_filled(right, 0.0, Color32::from_rgb(27, 67, 66));
    // Leave the shared edge open so the selected row flows into the detail pane.
    for edge in [
        [
            egui::pos2(right.left(), right.top() + 0.5),
            right.right_top() + egui::vec2(-0.5, 0.5),
        ],
        [
            right.right_top() + egui::vec2(-0.5, 0.5),
            right.right_bottom() - egui::vec2(0.5, 0.5),
        ],
        [
            right.right_bottom() - egui::vec2(0.5, 0.5),
            egui::pos2(right.left(), right.bottom() - 0.5),
        ],
    ] {
        painter.line_segment(edge, outline);
    }
    let choice = &choices[selected];
    let (kind, color) = choice.appearance();
    let mut title = egui::text::LayoutJob::simple(
        format!("{} · {}", choice.name, kind),
        egui::FontId::monospace(12.0),
        color,
        right.width() - 24.0,
    );
    title.wrap.max_rows = 1;
    title.wrap.break_anywhere = true;
    let title = ui.fonts_mut(|fonts| fonts.layout_job(title));
    painter.galley(right.min + egui::vec2(12.0, 6.0), title, color);
    let mut detail = egui::text::LayoutJob::simple(
        choice.detail.clone(),
        egui::FontId::proportional(11.0),
        Color32::from_rgb(224, 238, 233),
        right.width() - 24.0,
    );
    detail.wrap.max_rows = 4;
    let detail = ui.fonts_mut(|fonts| fonts.layout_job(detail));
    painter.galley(right.min + egui::vec2(12.0, 28.0), detail, Color32::WHITE);
    ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
        ui.set_width(left.width());
        egui::ScrollArea::vertical()
            .id_salt("completion_rows")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_height(96.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, choice) in choices.iter().enumerate() {
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 24.0),
                        egui::Sense::click(),
                    );
                    let active = index == selected;
                    if active && reveal {
                        ui.scroll_to_rect(rect, Some(egui::Align::Center));
                    }
                    let painter = ui.painter();
                    let fill = if active {
                        Color32::from_rgb(27, 67, 66)
                    } else if response.hovered() {
                        Color32::from_rgb(24, 43, 53)
                    } else {
                        Color32::from_rgb(12, 25, 33)
                    };
                    painter.rect_filled(rect, 0.0, fill);
                    if active {
                        painter.rect_filled(
                            egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                            0.0,
                            GREEN,
                        );
                        for y in [rect.top() + 0.5, rect.bottom() - 0.5] {
                            painter.line_segment(
                                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                                outline,
                            );
                        }
                    }
                    let (kind, color) = choice.appearance();
                    let badge = egui::Rect::from_min_size(
                        rect.min + egui::vec2(10.0, 3.0),
                        egui::vec2(38.0, 18.0),
                    );
                    painter.rect_filled(badge, 3.0, color.gamma_multiply(0.12));
                    painter.text(
                        badge.center(),
                        egui::Align2::CENTER_CENTER,
                        kind,
                        egui::FontId::monospace(10.0),
                        color,
                    );
                    let mut name = egui::text::LayoutJob::simple(
                        choice.name.clone(),
                        egui::FontId::monospace(12.0),
                        color,
                        split - 70.0,
                    );
                    name.wrap.max_rows = 1;
                    name.wrap.break_anywhere = true;
                    let name = ui.fonts_mut(|fonts| fonts.layout_job(name));
                    painter.galley(
                        rect.min + egui::vec2(58.0, (24.0 - name.size().y) / 2.0),
                        name,
                        color,
                    );
                    if response.clicked() {
                        accepted = Some(index);
                    }
                    response.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
            });
    });
    accepted
}

fn language_candidates(source: &str, cursor: usize, language: Language, bays: usize) -> Vec<Completion> {
    if language == Language::Python {
        return python_candidates(source, cursor, bays);
    }
    let (line, cursor, _) = line_bounds(source, cursor);
    if source[line..cursor].contains(';') {
        return vec![];
    }
    let symbol = |c: char| c.is_alphanumeric() || "_-!?".contains(c);
    let start = source[..cursor].rfind(|c| !symbol(c)).map_or(0, |i| i + 1);
    let end = source[cursor..]
        .find(|c| !symbol(c))
        .map_or(source.len(), |i| cursor + i);
    let prefix = &source[start..cursor];
    const SYMBOLS: &[(&str, &str)] = &[
        (
            "get-latest-data",
            "Current immutable observation • 2 cycles",
        ),
        ("refresh-target", "Refresh by ID • #f when lost"),
        ("data-time", "Observation time in seconds"),
        ("data-targets", "Contacts in this sample"),
        (
            "data-weapon",
            "(data-weapon data bay) • heading and shot cost",
        ),
        ("data-hull", "Observed hull integrity"),
        ("data-energy", "Available capacitor energy in MJ"),
        ("data-capacity", "Maximum energy in MJ"),
        ("data-reactor-power", "Reactor output in MW"),
        ("clock-time", "Simulation seconds"),
        ("clock-cycles", "Total cycles spent"),
        ("sleep", "Suspend for simulated seconds"),
        ("sleep-until", "Resume at absolute simulation time"),
        ("targets", "Frozen target list"),
        ("weapon-count", "(weapon-count) • Number of installed bays"),
        (
            "weapon-heading",
            "(weapon-heading bay) • Observed heading; zero-based bay index",
        ),
        ("weapon-shot-cost", "(weapon-shot-cost bay) • Shot cost in MJ"),
        (
            "weapon-set-desired-heading!",
            "(weapon-set-desired-heading! bay angle) • Independent bay aim • 24 cycles",
        ),
        (
            "weapon-fire!",
            "(weapon-fire! bay) • One shot • 4 cycles",
        ),
        (
            "lay-point-marker!",
            "(lay-point-marker! id heading dist) • String ID; clockwise ship-relative radians, metres • replaces same ID • 4 cycles",
        ),
        (
            "lay-angle-marker!",
            "(lay-angle-marker! id heading) • String ID; clockwise ship-relative radians • replaces same ID • 4 cycles",
        ),
        (
            "clear-marker!",
            "(clear-marker! id) • Remove marker; unknown IDs do nothing • 4 cycles",
        ),
        (
            "clear-all-markers!",
            "(clear-all-markers!) • Remove all debug markers • 4 cycles",
        ),
        ("target-id", "(target-id target)"),
        ("target-distance", "(target-distance target) • metres"),
        (
            "target-bearing",
            "(target-bearing target) • ship-relative radians, 0 ahead, clockwise",
        ),
        (
            "laser-heading",
            "(laser-heading) • ship-relative radians, 0 ahead, clockwise",
        ),
        (
            "laser-set-desired-heading!",
            "(laser-set-desired-heading! angle) • ship-relative radians, 0 ahead, clockwise • 24 cycles",
        ),
        ("laser-fire!", "(laser-fire!) • Returns a fire result • 4 cycles"),
        ("fire-success?", "True if the weapon discharged, including a miss"),
        ("fire-reason", "Failure reason or #f on discharge"),
        ("fire-timestamp", "Simulation seconds at the attempt"),
        ("define", "Define a variable or function"),
        ("lambda", "Create a function"),
        ("let", "Local bindings"),
        ("map", "Apply a function to each element"),
        ("filter", "Select elements with a predicate"),
        ("car", "First element"),
        ("cdr", "Remaining elements"),
        ("null?", "Test for an empty list"),
    ];
    SYMBOLS
        .iter()
        .filter(|(name, _)| name.starts_with(prefix) && *name != prefix)
        .map(|&(name, detail)| Completion {
            name: name.into(),
            detail: detail.into(),
            start,
            end,
        })
        .collect()
}
// Shared metadata for completion and passive cursor documentation.
const PYTHON_BUILTINS: &[(&str, &str)] = &[
    (
        "abs",
        "abs(x) -> number • Absolute value: abs(-3) is 3. For complex numbers, returns the magnitude.",
    ),
    (
        "max",
        "max(iterable, *, key=None, default=...) or max(a, b, ..., key=None) • Return the largest item. key selects the comparison value; default is only valid with an iterable. Example: max(targets, key=lambda t: t.distance).",
    ),
    (
        "min",
        "min(iterable, *, key=None, default=...) or min(a, b, ..., key=None) • Return the smallest item. key selects the comparison value; default is only valid with an iterable. Example: min(targets, key=lambda t: t.distance).",
    ),
    (
        "round",
        "round(number, ndigits=None) • Round to ndigits decimal places. Ties round to the even choice; floating-point representation can affect results.",
    ),
    (
        "sum",
        "sum(iterable, start=0) • Add numeric items to start and return the total.",
    ),
    (
        "len",
        "len(value) -> int • Number of items in a collection or characters in a string.",
    ),
    (
        "all",
        "all(iterable) -> bool • True if every item is truthy; also True for an empty iterable.",
    ),
    (
        "any",
        "any(iterable) -> bool • True if at least one item is truthy; False for an empty iterable.",
    ),
    (
        "bool",
        "bool(value=False) -> bool • Convert a value to True or False. Zero and empty collections are false.",
    ),
    (
        "int",
        "int(value=0) -> int; int(text, base=10) -> int • Convert to an integer. Float conversion truncates toward zero.",
    ),
    (
        "float",
        "float(value=0) -> float • Convert a number or numeric string to a floating-point number.",
    ),
    ("str", "str(value='') -> str • Convert a value to text."),
    (
        "list",
        "list(iterable=()) -> list • Create a mutable list from an iterable.",
    ),
    (
        "tuple",
        "tuple(iterable=()) -> tuple • Create an immutable sequence from an iterable.",
    ),
    (
        "set",
        "set(iterable=()) -> set • Create a collection of unique, hashable items.",
    ),
    (
        "dict",
        "dict(mapping_or_pairs=(), **items) -> dict • Create a dictionary from a mapping, key/value pairs, or keyword arguments.",
    ),
    (
        "range",
        "range(stop) or range(start, stop, step=1) • Integer sequence excluding stop. step must not be zero.",
    ),
    (
        "enumerate",
        "enumerate(iterable, start=0) -> iterator • Yield (index, item) pairs.",
    ),
    (
        "zip",
        "zip(*iterables, strict=False) -> iterator • Yield tuples of corresponding items. Normally stops at the shortest input.",
    ),
    (
        "map",
        "map(function, iterable, *iterables) -> iterator • Apply function to each item, or corresponding items from multiple iterables.",
    ),
    (
        "filter",
        "filter(function, iterable) -> iterator • Keep items for which function returns a truthy value. None keeps truthy items.",
    ),
    (
        "sorted",
        "sorted(iterable, *, key=None, reverse=False) -> list • Return a new sorted list. key selects the comparison value.",
    ),
    (
        "reversed",
        "reversed(sequence) -> iterator • Iterate through a sequence in reverse order.",
    ),
    (
        "Exception",
        "Exception(*args) • Base class for ordinary exceptions. Use raise Exception('message') to report a controller error.",
    ),
    (
        "ValueError",
        "ValueError(*args) • Exception for an argument with an acceptable type but an invalid value.",
    ),
];

const MATH_MEMBERS: &[(&str, &str)] = &[
    (
        "pi",
        "math.pi: float = 3.141592653589793 • The ratio of a circle's circumference to its diameter. Angles use radians; pi radians = 180 degrees.",
    ),
    (
        "tau",
        "math.tau: float = 6.283185307179586 • One full turn in radians; equal to 2 * pi.",
    ),
    (
        "e",
        "math.e: float = 2.718281828459045 • Base of the natural logarithm.",
    ),
    ("inf", "math.inf: float • Positive infinity."),
    (
        "nan",
        "math.nan: float • Not a number; use isnan(x) to test.",
    ),
    (
        "sin",
        "sin(x: float) -> float • Sine of an angle in radians.",
    ),
    (
        "cos",
        "cos(x: float) -> float • Cosine of an angle in radians.",
    ),
    (
        "tan",
        "tan(x: float) -> float • Tangent of an angle in radians.",
    ),
    (
        "asin",
        "asin(x: float) -> float • Inverse sine in radians; -1 <= x <= 1.",
    ),
    (
        "acos",
        "acos(x: float) -> float • Inverse cosine in radians; -1 <= x <= 1.",
    ),
    (
        "atan",
        "atan(x: float) -> float • Inverse tangent in radians.",
    ),
    (
        "atan2",
        "atan2(y: float, x: float) -> float • Angle in radians from the positive x axis; uses both signs to select the quadrant.",
    ),
    (
        "sqrt",
        "sqrt(x: float) -> float • Square root; x must be non-negative.",
    ),
    (
        "hypot",
        "hypot(*coordinates: float) -> float • Euclidean length of a vector.",
    ),
    (
        "degrees",
        "degrees(x: float) -> float • Convert radians to degrees.",
    ),
    (
        "radians",
        "radians(x: float) -> float • Convert degrees to radians.",
    ),
    (
        "floor",
        "floor(x: float) -> int • Largest integer less than or equal to x.",
    ),
    (
        "ceil",
        "ceil(x: float) -> int • Smallest integer greater than or equal to x.",
    ),
    (
        "isfinite",
        "isfinite(x: float) -> bool • True when x is neither infinity nor NaN.",
    ),
    ("isnan", "isnan(x: float) -> bool • Test whether x is NaN."),
    (
        "isclose",
        "isclose(a, b, *, rel_tol=1e-9, abs_tol=0.0) -> bool • Compare numbers with a tolerance.",
    ),
];

// Resolve simple imports without running an incomplete controller.
fn math_bindings(source: &str) -> std::collections::HashMap<String, String> {
    let mut bindings = std::collections::HashMap::from([("math".into(), "math".into())]);
    for line in source.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let (items, module) = if let Some(items) = line.strip_prefix("from math import ") {
            (items, false)
        } else if let Some(items) = line.strip_prefix("import ") {
            (items, true)
        } else {
            if let Some((name, _)) = line.split_once('=') {
                bindings.remove(name.trim());
            }
            continue;
        };
        for item in items.split(',') {
            let words: Vec<_> = item.split_whitespace().collect();
            if words.is_empty() {
                continue;
            }
            let name = words[0];
            if (module && name == "math")
                || (!module && MATH_MEMBERS.iter().any(|(n, _)| *n == name))
            {
                let alias = if words.len() == 3 && words[1] == "as" {
                    words[2]
                } else {
                    name
                };
                bindings.insert(
                    alias.into(),
                    if module {
                        "math".into()
                    } else {
                        format!("math.{name}")
                    },
                );
            }
        }
    }
    bindings
}

fn variable_at_cursor(source: &str, cursor: usize) -> Option<&str> {
    let (line, cursor, _) = line_bounds(source, cursor);
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let start = source[..cursor].rfind(|c| !ident(c)).map_or(0, |i| i + 1);
    let end = source[cursor..]
        .find(|c| !ident(c))
        .map_or(source.len(), |i| cursor + i);
    if start == end
        || source[line..start].contains(['#', '\'', '"'])
        || source[..start].ends_with('.')
    {
        return None;
    }
    Some(&source[start..end])
}

#[cfg(test)]
fn symbol_info(source: &str, cursor: usize, language: Language) -> Option<Completion> {
    installed_symbol_info(source,cursor,language,3)
}
fn installed_symbol_info(source: &str, cursor: usize, language: Language, bays:usize) -> Option<Completion> {
    let (_, cursor, _) = line_bounds(source, cursor);
    let symbol = |c: char| {
        c.is_alphanumeric()
            || if language == Language::Python {
                c == '_'
            } else {
                "_-!?".contains(c)
            }
    };
    let start = source[..cursor].rfind(|c| !symbol(c)).map_or(0, |i| i + 1);
    let end = source[cursor..]
        .find(|c| !symbol(c))
        .map_or(source.len(), |i| cursor + i);
    if start == end {
        return None;
    }
    let name = &source[start..end];
    let line = source[..start].rfind('\n').map_or(0, |i| i + 1);
    // Avoid presenting API information for prose inside comments or strings.
    if source[line..start].contains(['#', ';', '\'', '"']) {
        return None;
    }
    if language == Language::Python && !source[..start].ends_with('.') {
        if let Some(canonical) = math_bindings(&source[..end]).get(name) {
            if canonical == "math" {
                return Some(Completion {
                    name: "math".into(),
                    detail: "math • Mathematical functions and constants. Trigonometric functions use radians.".into(),
                    start,
                    end,
                });
            }
            let member = canonical.strip_prefix("math.")?;
            let &(name, detail) = MATH_MEMBERS.iter().find(|(n, _)| *n == member)?;
            return Some(Completion {
                name: name.into(),
                detail: detail.into(),
                start,
                end,
            });
        }
    }
    // Query at the beginning of the word so exact matches remain available.
    language_candidates(source, source[..start].chars().count(), language, bays)
        .into_iter()
        .find(|choice| choice.name == name)
}

// A tolerant binding scan also works before the current statement can be parsed.
fn local_bindings(source: &str) -> std::collections::BTreeMap<String, String> {
    use std::collections::BTreeMap;
    let valid = |name: &str| {
        let mut chars = name.chars();
        chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
            && chars.all(|c| c == '_' || c.is_alphanumeric())
    };
    let mut scopes: Vec<(usize, BTreeMap<String, String>)> = vec![(0, BTreeMap::new())];
    for (line_number, raw) in source.lines().enumerate() {
        let text = raw.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        let indent = raw
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum::<usize>();
        while scopes.len() > 1 && indent <= scopes.last().unwrap().0 {
            scopes.pop();
        }
        let detail = format!("Variable • defined on line {}", line_number + 1);
        let mut add_names = |text: &str| {
            for name in text.split(',') {
                let name = name.trim().trim_start_matches('*');
                let name = name.split(':').next().unwrap_or(name).trim();
                if valid(name) {
                    scopes
                        .last_mut()
                        .unwrap()
                        .1
                        .insert(name.into(), detail.clone());
                }
            }
        };
        if let Some(definition) = text
            .strip_prefix("def ")
            .or_else(|| text.strip_prefix("async def "))
        {
            if let Some((name, args)) = definition.split_once('(') {
                add_names(name);
                let mut locals = BTreeMap::new();
                for arg in args.split(')').next().unwrap_or("").split(',') {
                    let name = arg
                        .split([':', '='])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_start_matches('*');
                    if valid(name) {
                        locals.insert(
                            name.into(),
                            format!(
                                "Variable • parameter of {name_of_function} • line {}",
                                line_number + 1,
                                name_of_function = name_of_function(definition)
                            ),
                        );
                    }
                }
                scopes.push((indent, locals));
            }
        } else if let Some(rest) = text
            .strip_prefix("for ")
            .or_else(|| text.strip_prefix("async for "))
        {
            if let Some((names, _)) = rest.split_once(" in ") {
                add_names(names);
            }
        } else if let Some((left, right)) = text.split_once('=') {
            if !right.starts_with('=') && !left.ends_with(['!', '<', '>', '=']) {
                add_names(left);
            }
        } else if text.starts_with("import ") || text.starts_with("from ") {
            let imports = text
                .split_once("import ")
                .map(|(_, names)| names)
                .unwrap_or("");
            for item in imports.split(',') {
                let name = item
                    .split_once(" as ")
                    .map(|(_, alias)| alias)
                    .unwrap_or(item);
                add_names(name.trim());
            }
        }
    }
    let mut visible = BTreeMap::new();
    for (_, scope) in scopes {
        visible.extend(scope);
    }
    visible
}
fn name_of_function(definition: &str) -> &str {
    definition.split('(').next().unwrap_or("")
}

#[cfg(test)]
fn candidates(source: &str, cursor: usize) -> Vec<Completion> {
    python_candidates(source, cursor, 3)
}
fn python_candidates(source: &str, cursor: usize, bays:usize) -> Vec<Completion> {
    let (line, cursor, _) = line_bounds(source, cursor);
    if source[line..cursor].contains('#') {
        return vec![];
    }
    let expression = source[line..cursor].replace("()", "");
    let token = expression
        .rsplit(|c: char| !c.is_alphanumeric() && !"_.[]".contains(c))
        .next()
        .unwrap_or("");
    let (receiver, prefix) = token.rsplit_once('.').unwrap_or(("", token));
    let start = cursor - prefix.len();
    let end = source[cursor..]
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .map_or(source.len(), |i| cursor + i);
    let bindings = math_bindings(&source[..cursor]);
    let receiver = bindings
        .get(receiver)
        .map(String::as_str)
        .unwrap_or(receiver);
    // Resolve simple assignments even while the current expression is incomplete.
    let mut path = receiver.to_string();
    for statement in source[..line].lines().rev() {
        let Some((name, rhs)) = statement.trim().split_once('=') else {
            continue;
        };
        let root = path.split(['.', '[']).next().unwrap_or("");
        if !root.is_empty() && root == name.trim() {
            path = format!("{}{}", rhs.trim().replace("()", ""), &path[root.len()..]);
            if path.len() > 512 {
                break;
            }
        }
    }
    let receiver = path
        .strip_prefix("get_latest_data.")
        .or_else(|| path.strip_prefix("data."))
        .unwrap_or(&path);
    let members: &[(&str, &str)] = match receiver {
        path if path.ends_with(".fire") => &[
            ("success", "Boolean • weapon discharged, even if it missed"),
            ("reason", "None on discharge, otherwise INSUFFICIENT_ENERGY"),
        ],
        "clock" => &[
            ("time", "time() • Simulation seconds"),
            ("cycles", "cycles() • Total processor cycles spent"),
        ],
        "data" | "get_latest_data" => &[
            ("time", "Sample time in seconds"),
            ("ship", "Observed ship"),
            ("targets", "Immutable contacts, nearest first"),
        ],
        "ship.reactor" => &[("power", "Reactor output in MW (MJ per second)")],
        "math" => MATH_MEMBERS,
        "" => &[
            ("ship", "Ship • your systems and controls"),
            ("targets", "Contact list • nearest first • zero-based index"),
            ("True", "Boolean • enabled"),
            ("False", "Boolean • disabled"),
        ],
        "ship" => &[
            ("hull", "Hull integrity, percent"),
            ("capacitor", "Shared energy store"),
            ("reactor", "Reactor • charges the capacitor"),
            ("weapons", "Weapons • installed weapon systems"),
        ],
        "ship.capacitor" => &[("energy", "Available energy in MJ"), ("capacity", "Maximum stored energy in MJ")],
        "ship.weapons" => &[
            ("pulse_laser", "First weapon bay • alias of bay_1"),
            (
                "bays",
                "Tuple of installed weapon bays • zero-based index; iterate to control all weapons",
            ),
            ("bay_1", "First installed laser bay"),
            ("bay_2", "Second installed laser bay"),
            ("bay_3", "Third laser bay • Bastion only"),
        ],
        receiver
            if matches!(
                receiver,
                "ship.weapons.pulse_laser"
                    | "laser"
                    | "weapon"
                    | "ship.weapons.bay_1"
                    | "ship.weapons.bay_2"
                    | "ship.weapons.bay_3"
            ) || (receiver.starts_with("ship.weapons.bays[") && receiver.ends_with(']')) =>
        {
            &[
                ("shot_cost", "Energy required to fire once in MJ"),
                ("bay", "Zero-based bay index"),
                ("fire", "fire() → FireResult • success, reason, timestamp • 4 cycles"),
                (
                    "heading",
                    "Read-only ship-relative heading • radians in [0, 2π) • 0 ahead, positive clockwise",
                ),
                (
                    "set_desired_heading",
                    "set_desired_heading(angle) • ship-relative radians, 0 ahead, clockwise • turns over time • 24 cycles",
                ),
            ]
        }
        "target" => &[
            ("id", "Stable contact ID"),
            ("distance", "Distance in metres"),
            (
                "relative_bearing",
                "Ship-relative bearing • radians in [0, 2π) • 0 ahead, positive clockwise",
            ),
        ],
        receiver
            if receiver
                .strip_prefix("targets[")
                .and_then(|r| r.strip_suffix(']'))
                .and_then(|r| r.parse::<usize>().ok())
                .is_some() =>
        {
            &[
                (
                    "id",
                    "Read-only stable detection ID • unchanged when list order changes",
                ),
                ("distance", "Read-only observed distance • metres"),
                (
                    "relative_bearing",
                    "Read-only ship-relative bearing • radians in [0, 2π) • 0 ahead, positive clockwise",
                ),
            ]
        }
        _ => &[],
    };
    let mut choices: Vec<Completion> = members
        .iter()
        .filter(|(name, _)| match *name {
            "bay_2" => bays >= 2,
            "bay_3" => bays >= 3,
            _ => true,
        })
        .chain(
            [(
                "timestamp",
                "Simulation time in seconds",
            )]
            .iter()
            .filter(|_| !members.is_empty() && !matches!(receiver, "" | "clock" | "math")),
        )
        .chain(PYTHON_BUILTINS.iter().filter(|_| receiver.is_empty()))
        .chain(controller::DEBUG_API.iter().filter(|_| receiver.is_empty()))
        .filter(|(name, _)| name.starts_with(prefix) && *name != prefix)
        .map(|&(name, detail)| Completion {
            name: name.into(),
            detail: detail.into(),
            start,
            end,
        })
        .collect();
    if receiver.is_empty() {
        for (name, detail) in local_bindings(&source[..cursor]) {
            if name.starts_with(prefix) && name != prefix {
                choices.retain(|choice| choice.name != name);
                choices.push(Completion {
                    name,
                    detail,
                    start,
                    end,
                });
            }
        }
    }
    choices
}
fn apply_completion(source: &mut String, completion: &Completion) -> usize {
    source.replace_range(completion.start..completion.end, &completion.name);
    source[..completion.start].chars().count() + completion.name.chars().count()
}
impl Editor {
    fn switch_language(&mut self, language: Language) {
        self.drafts[self.language as usize] = self.source.clone();
        self.language = language;
        self.source = self.drafts[language as usize].clone();
        self.input = CodeInput::for_language(&self.source, language);
        self.cursor = 0;
        self.completions = false;
        self.message = "Draft switched. Deploy to run this language.".into();
        self.save_draft();
    }
    fn save_draft(&self) {
        let Some(path) = std::env::var_os("CIC_DRAFT_PATH") else {
            return;
        };
        let base = std::path::PathBuf::from(path);
        let _ = std::fs::write(base.with_extension("language"), self.language.name());
        let path = base.with_extension(self.language.extension());
        let temporary = path.with_extension("cic.tmp");
        if let Err(error) = std::fs::write(&temporary, &self.source)
            .and_then(|()| std::fs::rename(&temporary, &path))
        {
            bevy::log::warn!("Could not save development draft: {error}");
        }
    }
    fn select(&mut self, ctx: &egui::Context, start: usize, end: usize) {
        self.completions = false;
        self.input.select(start, end);
        self.input.focus(ctx);
    }
    fn complete(&mut self, completion: &Completion, ctx: &egui::Context) {
        self.trace.record(
            "completion.accept",
            format!(
                "name={:?} bytes={}..{}",
                completion.name, completion.start, completion.end
            ),
        );
        let start = self.source[..completion.start].chars().count();
        let end = self.source[..completion.end].chars().count();
        self.input.replace(start, end, &completion.name);
        self.cursor = apply_completion(&mut self.source, completion);
        self.save_draft();
        self.select(ctx, self.cursor, self.cursor);
        self.completions = false;
    }
    pub fn deploy(&mut self, sim: &mut Combat) {
        self.trace.record(
            "deploy.request",
            format!("tick={} source={:?}", sim.tick, self.source),
        );
        match controller::compile_language(&self.source, self.language) {
            Ok(program) => {
                sim.pending = Some(program);
                self.deployed = self.source.clone();
                self.message = "Deployment queued".into();
            }
            Err(error) => self.message = error,
        }
    }
    pub fn show(&mut self, panel: &mut egui::Ui, sim: &mut Combat) -> bool {
        let mut context_changed = false;
        let ctx = &panel.ctx().clone();
        if self.trace.enabled() {
            let events = ctx.input(|i| i.events.clone());
            if !events.is_empty() {
                self.trace.record(
                    "input",
                    format!(
                        "tick={} focus={:?} pointer={:?} before={} events={:?}",
                        sim.tick,
                        ctx.memory(|m| m.focused()),
                        ctx.input(|i| i.pointer.latest_pos()),
                        self.input.trace_position(),
                        events
                    ),
                );
            }
        }
        if sim.pending.is_none() && self.message == "Deployment queued" {
            self.message = sim
                .runtime_error
                .clone()
                .unwrap_or_else(|| "Controller deployed".into());
        }
        let focused = self.input.has_focus(ctx);
        // Cursor placement ends completion, even if the cursor hits a boundary.
        if !focused
            || ctx.input(|i| {
                i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            pressed: true,
                            key: Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::Home
                                | Key::End
                                | Key::PageUp
                                | Key::PageDown,
                            ..
                        }
                    )
                })
            })
        {
            self.completions = false;
        }
        if focused && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.find_open = true;
            self.focus_find = true;
        }
        if focused && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Space)) {
            self.completions = true;
            self.selected = 0;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5))
            || (focused && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)))
        {
            self.deploy(sim);
        }
        let choices = language_candidates(&self.source, self.cursor, self.language, sim.ship.spec().bays);
        if focused && self.completions && !choices.is_empty() {
            self.selected = self.selected.min(choices.len() - 1);
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                self.selected = (self.selected + 1) % choices.len();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                self.selected = (self.selected + choices.len() - 1) % choices.len();
            }
            if ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Tab)
                    || i.consume_key(Modifiers::NONE, Key::Enter)
            }) {
                self.complete(&choices[self.selected], ctx);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.completions = false;
            self.find_open = false;
        }
        let compiled = controller::compile_language(&self.source, self.language);
        let error_owned = compiled
            .as_ref()
            .err()
            .cloned()
            .or_else(|| sim.runtime_error.clone());
        let error = error_owned.as_ref();
        let error_line = error
            .and_then(|s| s.strip_prefix("Line "))
            .and_then(|s| s.split(':').next())
            .and_then(|s| s.parse::<usize>().ok());
        let dirty = self.source != self.deployed || self.language != sim.program.language;
        panel.scope(|ui| {
            ui.horizontal(|ui| {
                let mut selected_language = self.language;
                egui::ComboBox::from_id_salt("controller_language")
                    .width(136.).selected_text(format!("controller.{}", self.language.extension()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut selected_language, Language::Python, "Python");
                        ui.selectable_value(&mut selected_language, Language::Scheme, "Scheme");
                    });
                if selected_language != self.language { self.switch_language(selected_language); }
                ui.label(RichText::new(if sim.paused { "PAUSED" } else if !sim.is_running() { "STOPPED" } else if dirty { "MODIFIED" } else if sim.pending.is_some() { "QUEUED" } else { "DEPLOYED" }).color(if dirty { Color32::from_rgb(244,193,115) } else { GREEN }).size(11.0));
                if ui.small_button("Find").clicked() { self.find_open = !self.find_open; self.focus_find = self.find_open; }
                if ui.small_button("Complete").clicked() { self.select(ctx, self.cursor, self.cursor); self.completions = true; self.selected = 0; }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(compiled.is_ok(), egui::Button::new(RichText::new("Deploy").color(Color32::BLACK).monospace()).fill(GREEN)).on_hover_text("F5 or Cmd/Ctrl+Enter • apply when simulation runs").clicked() { self.deploy(sim); }
                });
            });
            if self.find_open {
                ui.horizontal(|ui| {
                    let response = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Find in controller…").desired_width(220.0));
                    if self.focus_find { response.request_focus(); self.focus_find = false; }
                    let count = if self.query.is_empty() { 0 } else { self.source.matches(&self.query).count() };
                    ui.label(format!("{count} matches"));
                    if ui.button("Next ↓").clicked() || (response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                        let start = byte_index(&self.source, self.cursor);
                        if !self.query.is_empty() {
                            if let Some(found) = self.source[start..].find(&self.query).map(|i| i+start).or_else(|| self.source.find(&self.query)) {
                                let first = self.source[..found].chars().count(); self.cursor = first + self.query.chars().count(); self.select(ctx, first, self.cursor);
                            }
                        }
                    }
                });
            }
            ui.separator();
            let height = (ui.max_rect().bottom().min(ctx.content_rect().bottom()) - ui.cursor().min.y - 49.0).max(65.);
            let before=self.source.clone();
            let cursor_before=self.cursor;
            let typed_completion_char = ctx.input(|i| i.events.iter().rev().find_map(|event| {
                if let egui::Event::Text(text) = event {
                    Some(text.chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.'))
                } else { None }
            }).unwrap_or(false));
            self.input.show(ui,height,sim,dirty,error_line);
            self.source=self.input.text();
            if self.source != before {
                self.save_draft();
            }
            self.cursor=self.input.cursor();
            if self.source != before || self.cursor != cursor_before {
                self.completions = self.source != before
                    && typed_completion_char
                    && !self.input.has_selection()
                    && !language_candidates(&self.source, self.cursor, self.language, sim.ship.spec().bays).is_empty();
                self.selected=0;
            }
            let (start, cursor, _) = line_bounds(&self.source, self.cursor);
            let row = self.source[..cursor].chars().filter(|c| *c == '\n').count()+1;
            let col = self.source[start..cursor].chars().count()+1;
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Ln {row}, Col {col}")).monospace().size(11.0).color(MUTED));
                ui.label(RichText::new(self.language.name()).size(11.0).color(MUTED));
            });
            ui.separator();
            if let Some((offset, problem)) = self.input.syntax_problem(row) {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button(RichText::new("Syntax").color(RED)).on_hover_text("Go to syntax error").clicked() {
                        self.cursor = offset;
                        self.select(ctx,offset,offset);
                    }
                    ui.label(RichText::new(problem).color(RED).size(11.0));
                });
            } else if let Some(error) = error {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button(RichText::new("Problem").color(RED)).clicked() {
                        if let Some(line) = error_line {
                            let offset = self.source.split_inclusive('\n').take(line-1).map(|s| s.chars().count()).sum();
                            self.cursor = offset; self.select(ctx, offset, offset);
                        }
                    }
                    ui.label(RichText::new(error).color(RED).size(11.0));
                });
            } else if self.language == Language::Python {
                ui.label(RichText::new("Ruff · No syntax errors").color(MUTED).size(10.0));
            } else { ui.label(RichText::new("Syntax checked on deploy").color(MUTED).size(10.0)); }
            context_changed = (self.completions && self.input.has_focus(ctx)) || self.cursor != cursor_before || self.source != before;
        });
        if self.trace.enabled() {
            let state = format!(
                "{} focus={:?} completion_open={} selected={} options={:?} status={:?}",
                self.input.trace_position(),
                ctx.memory(|m| m.focused()),
                self.completions,
                self.selected,
                language_candidates(&self.source, self.cursor, self.language, sim.ship.spec().bays)
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>(),
                self.message
            );
            if state != self.traced_state {
                self.trace
                    .record("editor.state", format!("tick={} {state}", sim.tick));
                self.traced_state = state;
            }
            if self.source != self.traced_source {
                self.trace.record(
                    "editor.source",
                    format!("tick={} source={:?}", sim.tick, self.source),
                );
                self.traced_source = self.source.clone();
            }
        }
        context_changed
    }
    pub fn context(&mut self, ui: &mut egui::Ui, sim:&Combat) {
        let ctx = &ui.ctx().clone();

            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 140.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                let choices = language_candidates(&self.source, self.cursor, self.language, sim.ship.spec().bays);
                if self.completions && !choices.is_empty() && self.input.has_focus(ctx) {
                    self.selected = self.selected.min(choices.len()-1);
                    if let Some(index) = completion_rows(ui, &choices, self.selected) {
                        self.complete(&choices[index], ctx);
                    }
                    ui.label(RichText::new("↑/↓ select   Tab/Enter insert   Esc dismiss").monospace().size(10.0).color(MUTED));
                } else {
                    let variable = variable_at_cursor(&self.source, self.cursor);
                    let values: Vec<_> = sim.variable_values.values().filter(|(value, _)|
                        self.language == sim.program.language && variable == Some(value.name.as_str())
                    ).take(3).collect();
                    if !values.is_empty() {
                        ui.label(RichText::new("LAST RUNTIME VALUE").monospace().size(10.0).color(MUTED));
                        for (value, tick) in values {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(format!("{}: {} = {}", value.name, value.kind, value.display)).monospace().size(11.0).color(GREEN));
                                ui.label(RichText::new(format!("{} · observed {:.3} s", value.scope, *tick as f64 / 1e6)).size(10.0).color(MUTED));
                            });
                        }
                        if sim.variable_values.values().any(|(value, _)| variable == Some(value.name.as_str()) && value.kind == "Target") {
                            ui.label(RichText::new("Call target() for a fresh observation by ID. Returns None if lost.").size(10.0).color(MUTED));
                        }
                        if self.source != sim.program.source {
                            ui.label(RichText::new("From deployed code; this draft has changes.").size(10.0).color(MUTED));
                        }
                        if let Some(info) = installed_symbol_info(&self.source, self.cursor, self.language,sim.ship.spec().bays) {
                            ui.label(RichText::new(info.detail).size(11.0));
                        }
                    } else if let Some(info) = installed_symbol_info(&self.source, self.cursor, self.language,sim.ship.spec().bays) {
                        let (kind, color) = info.appearance();
                        ui.label(RichText::new("AT CURSOR").monospace().size(10.0).color(MUTED));
                        egui::Frame::new().fill(Color32::from_rgb(20, 45, 48)).inner_margin(10.0).show(ui, |ui| {
                            ui.set_min_width((ui.available_width() - 20.0).max(0.0));
                            ui.label(RichText::new(format!("{} · {}", info.name, kind)).monospace().size(12.0).color(color));
                            ui.label(RichText::new(info.detail).size(11.0));
                        });
                    } else if self.language == Language::Python && variable.is_some_and(|name| !["if", "else", "elif", "for", "while", "in", "def", "return", "import", "from", "as", "pass", "and", "or", "not"].contains(&name)) {
                        ui.label(RichText::new(format!("{} · no runtime value recorded", variable.unwrap())).monospace().size(11.0).color(MUTED));
                        ui.label(RichText::new("Values appear when the deployed controller executes the assignment.").size(10.0).color(MUTED));
                    } else {
                        ui.label(RichText::new(&self.message).monospace().size(11.0).color(MUTED));
                    }
                    ui.label(RichText::new("Ctrl+Space complete  Cmd/Ctrl+F find  F5 deploy").monospace().size(10.0).color(MUTED));
                }
            });
            ui.collapsing("API reference & language", |ui| {
                ui.label("Reads capture current state. Commands apply when execution finishes. Each VM step costs one cycle plus API costs.");
                if self.language == Language::Python { for (name, help) in controller::DEBUG_API { ui.label(RichText::new(*name).monospace().size(11.0)); ui.label(RichText::new(*help).color(MUTED).size(11.0)); } }
                for (statement, help) in if self.language == Language::Python { controller::API } else { controller::SCHEME_API } { ui.label(RichText::new(*statement).monospace().size(11.0)); ui.label(RichText::new(*help).color(MUTED).size(11.0)); }
            });

    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn languages_keep_separate_drafts_and_deploy_selected_runtime() {
        let mut editor = Editor::default();
        editor.language = Language::Python;
        editor.source = "x = 42".into();
        editor.switch_language(Language::Scheme);
        editor.source = "(define x 42)".into();
        editor.switch_language(Language::Python);
        assert_eq!(editor.source, "x = 42");
        editor.switch_language(Language::Scheme);
        assert_eq!(editor.source, "(define x 42)");
        let mut sim = Combat::default();
        editor.deploy(&mut sim);
        assert_eq!(sim.pending.as_ref().unwrap().language, Language::Scheme);
        sim.step();
        assert_eq!(sim.program.language, Language::Scheme);
        assert!(sim.runtime_error.is_none());
    }
    #[test]
    fn completes_user_variables_in_unfinished_expressions() {
        let mut source = "if targets:\n    max_rot_dist = math.pi\n    for target in targets:\n        rot_distance = 1\n        max_rot_dist = max(max_r".to_string();
        let choices = candidates(&source, source.chars().count());
        let choice = choices.iter().find(|c| c.name == "max_rot_dist").unwrap();
        assert_eq!(choice.appearance().0, "var");
        assert!(choice.detail.contains("line"));
        apply_completion(&mut source, choice);
        assert!(source.ends_with("max(max_rot_dist"));
        assert!(
            candidates("value = 1\nship.va", 17)
                .iter()
                .all(|c| c.name != "value")
        );
    }
    #[test]
    fn completion_only_offers_installed_bays() {
        let source = "data.ship.weapons.";
        for class in crate::loadout::ShipClass::ALL {
            let count = class.spec().bays;
            let options = python_candidates(source, source.len(), count);
            for bay in 1..=3 {
                assert_eq!(options.iter().any(|c| c.name == format!("bay_{bay}")), bay <= count);
            }
        }
    }
    #[test]
    fn local_completion_respects_function_boundaries() {
        let source = "global_value = 1\ndef first(parameter):\n    private_value = 2\n    par";
        let names = candidates(source, source.chars().count());
        assert!(names.iter().any(|c| c.name == "parameter"));
        let source = "global_value = 1\ndef first(parameter):\n    private_value = 2\ndef second():\n    pri";
        assert!(
            candidates(source, source.chars().count())
                .iter()
                .all(|c| c.name != "private_value")
        );
        let source = "# fake_value = 1\nfak";
        assert!(candidates(source, source.chars().count()).is_empty());
    }
    #[test]
    fn builtin_docs_and_completion_share_the_catalogue() {
        for &(name, detail) in PYTHON_BUILTINS {
            let source = format!("value = {name}(");
            let cursor = source.len() - 1;
            let info = symbol_info(&source, cursor, Language::Python).unwrap();
            assert_eq!(info.name, name);
            assert_eq!(info.detail, detail);
        }
        assert!(candidates("ma", 2).iter().any(|c| c.name == "max"));
        assert!(candidates("ship.ma", 7).iter().all(|c| c.name != "max"));
        assert!(symbol_info("ship.max", 8, Language::Python).is_none());
        assert!(symbol_info("# abs", 5, Language::Python).is_none());
    }
    #[test]
    fn cursor_docs_resolve_imports_and_exact_members() {
        for source in [
            "from math import pi\nif pi",
            "import math as m\nm.pi",
            "math.pi",
            "from math import pi as angle\nangle",
        ] {
            let info = symbol_info(source, source.chars().count(), Language::Python).unwrap();
            assert_eq!(info.name, "pi");
            assert_eq!(info.appearance().0, "float");
            assert!(info.detail.contains("3.14159"));
        }
        let source = "from math import pi\nif pi";
        assert_eq!(
            symbol_info(source, source.chars().count() - 1, Language::Python)
                .unwrap()
                .name,
            "pi"
        );
        for source in ["pi", "unknown.pi", "# math.pi", "value = \"math.pi"] {
            assert!(
                symbol_info(source, source.chars().count(), Language::Python).is_none(),
                "{source}"
            );
        }
        let shadowed = "from math import pi\npi = 3\npi";
        let info = symbol_info(shadowed, shadowed.len(), Language::Python).unwrap();
        assert_eq!(info.appearance().0, "var");
        assert!(!info.detail.contains("3.14159"));
        let source = "laser.set_desired_heading";
        assert!(
            symbol_info(source, source.len(), Language::Python)
                .unwrap()
                .detail
                .contains("24 cycles")
        );
        let source = "import math as m\nm.s";
        assert!(
            candidates(source, source.len())
                .iter()
                .any(|c| c.name == "sin")
        );
    }
    #[test]
    fn scheme_completion_replaces_whole_hyphenated_symbol() {
        let mut source = "(laser-set-desired-h 1.0)".to_string();
        let cursor = source.find(" 1.0").unwrap();
        let choices = language_candidates(&source, cursor, Language::Scheme, 1);
        assert_eq!(choices.len(), 1);
        apply_completion(&mut source, &choices[0]);
        assert_eq!(source, "(laser-set-desired-heading! 1.0)");
    }
    #[test]
    fn navigation_does_not_open_completion_but_typing_does() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        editor.source = "ship.\nship.\nship.".into();
        editor.input = CodeInput::new(&editor.source);
        editor.cursor = 5;
        editor.select(&ctx, 5, 5);
        let mut sim = Combat::new(crate::sim::Level::Interdiction);
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut frame = |editor: &mut Editor, events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ctx| { egui::CentralPanel::default().show(ctx, |ui| editor.show(ui, &mut sim)); },
            );
        };
        frame(&mut editor, vec![]);
        frame(&mut editor, vec![]); // Native TextEdit installs its focus filter on the following frame.
        frame(&mut editor, vec![key(Key::ArrowDown)]);
        assert_eq!(editor.cursor, 11);
        assert!(!editor.completions);
        frame(&mut editor, vec![]);
        frame(&mut editor, vec![key(Key::ArrowDown)]);
        assert_eq!(editor.cursor, 17);
        assert!(!editor.completions);
        frame(&mut editor, vec![egui::Event::Text("w".into())]);
        assert!(editor.completions);
        frame(&mut editor, vec![key(Key::Escape)]);
        frame(&mut editor, vec![key(Key::ArrowUp)]);
        assert!(!editor.completions);
        frame(&mut editor, vec![egui::Event::Paste("w".into())]);
        assert!(!editor.completions);
    }
    #[test]
    fn refresh_completions_follow_snapshot_members() {
        for (source, expected) in [
            ("get_latest_data().ship.reactor.", "power"),
            ("get_latest_data().ship.capacitor.", "energy"),
            (
                "sample = get_latest_data()\ntrack = sample.targets[0]\ntrack().",
                "distance",
            ),
            (
                "data = get_latest_data()\nlaser = data.ship.weapons.bays[0]\nlaser().",
                "fire",
            ),
            ("clock.", "cycles"),
        ] {
            assert!(
                candidates(source, source.len())
                    .iter()
                    .any(|c| c.name == expected),
                "{source}"
            );
        }
    }

    #[test]
    fn completions_ignore_spacing_but_respect_receiver() {
        let s = "ship.weapons.pulse_laser.set_desired_heading(";
        assert!(candidates(s, s.len()).iter().any(|c| c.name == "targets"));
        assert!(candidates("target.ship", 11).is_empty());
    }
    #[test]
    fn unicode_cursor_and_comments_are_safe() {
        let s = "# π\nship.";
        assert_eq!(line_bounds(s, s.chars().count()), (5, s.len(), s.len()));
        assert!(candidates("# ship", 6).is_empty());
    }
    #[test]
    fn completes_member_inside_argument_without_changing_surroundings() {
        let mut source = "inspect(ship.weapons.p) # keep".to_owned();
        let cursor = source.find(".p)").unwrap() + 2;
        let choices = candidates(&source, cursor);
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].name, "pulse_laser");
        apply_completion(&mut source, &choices[0]);
        assert_eq!(
            source,
            "inspect(ship.weapons.pulse_laser) # keep"
        );
    }
    #[test]
    fn completion_replaces_identifier_suffix_and_handles_unicode_comments() {
        let mut source = "# π\nship.weapons.pulse_laser".to_owned();
        let cursor = source.chars().count() - "ulse_laser".len();
        let choices = candidates(&source, cursor);
        apply_completion(&mut source, &choices[0]);
        assert_eq!(source, "# π\nship.weapons.pulse_laser");
        assert_eq!(candidates("ship.weapons.", 13)[0].name, "pulse_laser");
    }
    #[test]
    fn indexed_contact_completion_preserves_the_index() {
        let mut source = "targets[12].di".to_owned();
        let choices = candidates(&source, source.len());
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].name, "distance");
        apply_completion(&mut source, &choices[0]);
        assert_eq!(source, "targets[12].distance");
    }
}
