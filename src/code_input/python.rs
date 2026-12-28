use ruff_python_ast::{Expr, PySourceType, token::TokenKind as K, visitor::Visitor};
use ruff_text_size::Ranged;
use std::ops::Range;

// Find the outermost expression containing both sides of the break. Wrapping
// only a child expression can change precedence.
struct ExpressionAt {
    offset: usize,
    span: Option<Range<usize>>,
}
impl<'a> Visitor<'a> for ExpressionAt {
    fn visit_expr(&mut self, expr: &'a Expr) {
        let span = expr.start().to_usize()..expr.end().to_usize();
        if span.start < self.offset && self.offset < span.end {
            self.span = Some(span);
        }
    }
}

fn indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

// Input and output offsets here are UTF-8 bytes. The widget uses characters.
pub(super) fn split(source: &str, selection: Range<usize>) -> (Range<usize>, String, usize) {
    let at = selection.start;
    let line = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = source[selection.end..]
        .find('\n')
        .map_or(source.len(), |i| selection.end + i);
    let current = &source[line..at];
    let parsed = ruff_python_parser::parse_unchecked_source(source, PySourceType::Python);
    let mut base = None;
    let mut depth = 0usize;
    let mut last = None;
    let mut inside_token = false;
    let mut header = false;
    for token in parsed.tokens().iter() {
        let start = token.start().to_usize();
        let kind = token.kind();
        if start >= at {
            if start >= end {
                break;
            }
            if !kind.is_trivia() && !kind.is_any_newline() {
                header = kind == K::Colon;
            }
            continue;
        }
        if token.end().to_usize() > at {
            inside_token = true;
        }
        if kind == K::Newline {
            base = None;
            depth = 0;
            last = None;
            continue;
        }
        if kind.is_trivia() || matches!(kind, K::Indent | K::Dedent) {
            continue;
        }
        base.get_or_insert(start);
        last = Some(kind);
        match kind {
            K::Lpar | K::Lsqb | K::Lbrace => depth += 1,
            K::Rpar | K::Rsqb | K::Rbrace => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    let base_indent = base.map_or(indent(current), |start| {
        let first = source[..start].rfind('\n').map_or(0, |i| i + 1);
        indent(&source[first..start])
    });
    let plain = |spaces: &str| {
        let text = format!("\n{spaces}");
        let caret = text.len();
        (selection.clone(), text, caret)
    };
    if inside_token {
        return plain(indent(current));
    }
    let left = current.trim_end().len() + line;
    let right = end - source[selection.end..end].trim_start().len();
    if selection.is_empty() && left > line && right < end {
        let mut expr = ExpressionAt {
            offset: at,
            span: None,
        };
        expr.visit_body(&parsed.syntax().body);
        if let Some(span) = expr.span.filter(|s| {
            depth == 0 && s.start >= line && s.end <= end && s.start < left && right < s.end
        }) {
            let extra = if header { "        " } else { "    " };
            let mut text = format!("({}\n{base_indent}{extra}", &source[span.start..left]);
            let caret = text.len();
            text.push_str(&source[right..span.end]);
            text.push(')');
            return (span, text, caret);
        }
    }
    if depth > 0 {
        let levels = depth + usize::from(header);
        let spaces = format!("{base_indent}{}", "    ".repeat(levels));
        if selection.is_empty() && left > line && right < end {
            let text = format!("\n{spaces}");
            let caret = text.len();
            return (left..right, text, caret);
        }
        return plain(&spaces);
    }
    if last == Some(K::Colon) {
        return plain(&format!("{base_indent}    "));
    }
    plain(base_indent)
}

#[derive(Debug)]
pub(super) struct Diagnostic {
    pub column: usize,
    pub width: usize,
    pub offset: usize,
    pub message: String,
}

// Keep the first error on each line. Parser recovery can report several
// consequences of one missing token at the same position.
pub(super) fn diagnostics(source: &str) -> std::collections::BTreeMap<usize, Diagnostic> {
    let mut errors = std::collections::BTreeMap::new();
    if source.len() > 64 * 1024 {
        return errors;
    }
    let parsed = ruff_python_parser::parse_unchecked_source(source, PySourceType::Python);
    if parsed.errors().is_empty() {
        return errors;
    }
    let mut lines = vec![(0, 0)];
    for (offset, (byte, c)) in source.char_indices().enumerate() {
        if c == '\n' {
            lines.push((byte + 1, offset + 1));
        }
    }
    for error in parsed.errors() {
        let start = error.start().to_usize();
        let row = lines.partition_point(|&(byte, _)| byte <= start);
        errors.entry(row).or_insert_with(|| {
            let (byte, offset) = lines[row - 1];
            let column = source[byte..start].chars().count();
            let width = source[start..error.end().to_usize()]
                .chars()
                .take_while(|&c| c != '\n')
                .count();
            Diagnostic {
                column,
                width,
                offset: offset + column,
                message: error.error.to_string(),
            }
        });
    }
    errors
}

#[cfg(test)]
mod tests {
    fn enter(marked: &str) -> String {
        let at = marked.find('|').unwrap();
        let mut source = marked.replace('|', "");
        let (span, text, _) = super::split(&source, at..at);
        source.replace_range(span, &text);
        source
    }

    #[test]
    fn splits_expressions_without_operator_rules() {
        for (source, expected) in [
            ("τ = 2 * |math.pi", "τ = (2 *\n    math.pi)"),
            (
                "if x |< y:  # test\n    pass",
                "if (x\n        < y):  # test\n    pass",
            ),
            ("x = max(a,| b)", "x = max(a,\n    b)"),
            ("x = [a, |b]", "x = [a,\n    b]"),
            (
                "if (x |and y):\n    pass",
                "if (x\n        and y):\n    pass",
            ),
            (
                "def f():\n    return a |+ b",
                "def f():\n    return (a\n        + b)",
            ),
        ] {
            let result = enter(source);
            assert_eq!(result, expected);
            ruff_python_parser::parse_module(&result).unwrap();
        }
    }

    #[test]
    fn handles_partial_code_and_comments() {
        assert_eq!(enter("if ok: # why|"), "if ok: # why\n    ");
        assert_eq!(enter("values = [|"), "values = [\n    ");
        assert_eq!(enter("if '#':|"), "if '#':\n    ");
        assert_eq!(enter("x = (a\n    + b)|"), "x = (a\n    + b)\n");
        assert_eq!(enter("if a:\n    f(|"), "if a:\n    f(\n        ");
    }
}
