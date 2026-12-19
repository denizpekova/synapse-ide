use crate::ui::theme::ZeronTheme;
use gpui::{div, prelude::*, px, AnyElement, FontWeight, SharedString};

enum InlineSpan {
    Text(String),
    Bold(String),
    Code(String),
    Link(String),
}

fn parse_inline(line: &str) -> Vec<InlineSpan> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    let flush = |buf: &mut String, out: &mut Vec<InlineSpan>| {
        if !buf.is_empty() {
            out.push(InlineSpan::Text(std::mem::take(buf)));
        }
    };

    while i < chars.len() {
        // Inline code `...`
        if chars[i] == '`' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == '`') {
                flush(&mut buf, &mut out);
                let code: String = chars[i + 1..i + 1 + rel_end].iter().collect();
                out.push(InlineSpan::Code(code));
                i += rel_end + 2;
                continue;
            }
        }

        // Bold **...**
        if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(rel_end) = chars[i + 2..]
                .windows(2)
                .position(|w| w[0] == '*' && w[1] == '*')
            {
                flush(&mut buf, &mut out);
                let bold: String = chars[i + 2..i + 2 + rel_end].iter().collect();
                out.push(InlineSpan::Bold(bold));
                i += rel_end + 4;
                continue;
            }
        }

        // Link [text](url)
        if chars[i] == '[' {
            if let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']') {
                let after = i + 1 + close_bracket + 1;
                if after < chars.len() && chars[after] == '(' {
                    if let Some(close_paren) = chars[after + 1..].iter().position(|&c| c == ')') {
                        flush(&mut buf, &mut out);
                        let label: String = chars[i + 1..i + 1 + close_bracket].iter().collect();
                        out.push(InlineSpan::Link(label));
                        i = after + 1 + close_paren + 1;
                        continue;
                    }
                }
            }
        }

        buf.push(chars[i]);
        i += 1;
    }

    flush(&mut buf, &mut out);
    out
}

fn render_inline_line(line: &str, text_size: f32) -> AnyElement {
    let spans = parse_inline(line);
    if spans.len() == 1 {
        if let InlineSpan::Text(t) = &spans[0] {
            return div()
                .min_w_0()
                .text_size(px(text_size))
                .line_height(px(text_size * 1.58))
                .text_color(ZeronTheme::text_primary())
                .child(t.clone())
                .into_any_element();
        }
    }

    let mut row = div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x(px(2.0))
        .gap_y(px(2.0))
        .min_w_0();

    for span in spans {
        match span {
            InlineSpan::Text(t) => {
                row = row.child(
                    div()
                        .min_w_0()
                        .text_size(px(text_size))
                        .line_height(px(text_size * 1.58))
                        .text_color(ZeronTheme::text_primary())
                        .child(t),
                );
            }
            InlineSpan::Bold(b) => {
                row = row.child(
                    div()
                        .text_size(px(text_size))
                        .line_height(px(text_size * 1.58))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::rgb(0xf6f6f8))
                        .child(b),
                );
            }
            InlineSpan::Code(c) => {
                let copy_val = c.clone();
                row = row.child(
                    div()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(gpui::rgb(0x282230))
                        .cursor_pointer()
                        .hover(|el| el.bg(gpui::rgb(0x3a2f4a)))
                        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                copy_val.clone(),
                            ));
                        })
                        .font_family(crate::ui::fonts::CODE_FONT)
                        .text_size(px(text_size - 1.5))
                        .text_color(gpui::rgb(0xc7a8ff))
                        .child(c),
                );
            }
            InlineSpan::Link(label) => {
                row = row.child(
                    div()
                        .text_size(px(text_size))
                        .line_height(px(text_size * 1.58))
                        .text_color(gpui::rgb(0xa992d6))
                        .underline()
                        .child(label),
                );
            }
        }
    }

    row.into_any_element()
}

pub fn render_markdown(content: &str) -> AnyElement {
    let mut col = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(8.0));

    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines: Vec<String> = Vec::new();

    let flush_code = |col: gpui::Div, lang: &str, lines: &[String]| -> gpui::Div {
        let joined = lines.join("\n");
        let copy_code = joined.clone();
        let lang_label = if lang.is_empty() {
            "code".to_string()
        } else {
            lang.to_string()
        };
        let block = div()
            .w_full()
            .my(px(2.0))
            .rounded(px(10.0))
            .bg(gpui::rgb(0x121215))
            .border_1()
            .border_color(gpui::rgb(0x242429))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.0))
                    .py(px(5.0))
                    .border_b_1()
                    .border_color(gpui::rgb(0x1e1e23))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(ZeronTheme::text_muted())
                            .child(SharedString::from(lang_label)),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .text_size(px(10.5))
                            .text_color(ZeronTheme::text_muted())
                            .cursor_pointer()
                            .hover(|el| {
                                el.bg(ZeronTheme::hover_bg())
                                    .text_color(ZeronTheme::text_primary())
                            })
                            .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                cx.stop_propagation();
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                    copy_code.clone(),
                                ));
                            })
                            .child("Kopyala"),
                    ),
            )
            .child(
                div()
                    .p(px(12.0))
                    .font_family(crate::ui::fonts::CODE_FONT)
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(gpui::rgb(0xd8d8e0))
                    .child(joined),
            );

        col.child(block)
    };

    for raw in content.lines() {
        let trimmed = raw.trim();

        if trimmed.starts_with("```") {
            if !in_code {
                in_code = true;
                code_lang = trimmed.trim_start_matches("```").trim().to_string();
                code_lines.clear();
            } else {
                in_code = false;
                col = flush_code(col, &code_lang, &code_lines);
                code_lines.clear();
                code_lang.clear();
            }
            continue;
        }

        if in_code {
            code_lines.push(raw.to_string());
            continue;
        }

        if trimmed.is_empty() {
            continue;
        }

        // Headings
        if let Some(rest) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            col = col.child(
                div()
                    .pt(px(4.0))
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(0xf4f4f6))
                    .child(rest.to_string()),
            );
            continue;
        }

        // Bullet list item with Zeron 5px violet dot
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            col = col.child(
                div()
                    .w_full()
                    .min_w_0()
                    .pl(px(6.0))
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .child(
                        div()
                            .mt(px(8.5))
                            .w(px(5.0))
                            .h(px(5.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(gpui::rgb(0x8c6bb1)),
                    )
                    .child(div().flex_1().min_w_0().child(render_inline_line(item, 13.5))),
            );
            continue;
        }

        // Regular paragraph
        col = col.child(render_inline_line(trimmed, 13.5));
    }

    if in_code && !code_lines.is_empty() {
        col = flush_code(col, &code_lang, &code_lines);
    }

    col.into_any_element()
}
