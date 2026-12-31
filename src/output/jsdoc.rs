use {
    tsrs_ast::{Node, Symbol, SymbolFlags, get_source_file_of_node, is_variable_declaration},
    tsrs_core::P,
    tsrs_scanner::{get_leading_comment_ranges, get_text_of_jsdoc_comment, get_trailing_comment_ranges},
};

fn jsdoc(node: P<Node>) -> Option<P<Node>> {
    node.jsdoc(None).last().copied().or_else(|| {
        if !is_variable_declaration(node) {
            return None;
        }
        node.parent()?.parent()?.jsdoc(None).last().copied()
    })
}

/// Preserve the entire comment, including whitespace inside examples.
pub(super) fn raw(node: P<Node>) -> Option<String> {
    let doc = jsdoc(node)?;
    let text = get_source_file_of_node(node)?.text();

    // The JSDoc node starts at the preceding trivia, not the opening slash.
    let start = doc.pos().source_offset()?;
    let end = doc.end().source_offset()?;
    let range = get_leading_comment_ranges(text, start).chain(get_trailing_comment_ranges(text, start)).find(|range| range.end() == end)?;

    let start = range.pos() as usize;
    let padding = text[..start].rsplit_once('\n').map_or(&text[..start], |(_, line)| line);
    let padding = if padding.trim().is_empty() { padding } else { "" };

    Some(text[start..end as usize].lines().map(|line| line.strip_prefix(padding).unwrap_or(line)).collect::<Vec<_>>().join("\n"))
}

pub(super) fn for_symbol(symbol: P<Symbol>) -> Option<String> {
    let mut docs = symbol.declarations().iter().copied().filter_map(raw);
    let first = docs.next()?;
    if symbol.flags().intersects(SymbolFlags::Property) && docs.any(|doc| doc != first) {
        return None;
    }
    Some(first)
}

/// Prefer the first sentence of @summary over the description.
pub fn summary(node: P<Node>) -> Option<String> {
    let doc = jsdoc(node)?.as_jsdoc();

    let text = doc
        .tags()
        .and_then(|tags| tags.nodes().iter().find(|tag| tag.tag_name().text() == "summary"))
        .map(|tag| get_text_of_jsdoc_comment(tag.as_jsdoc_unknown_tag().comment()))
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| get_text_of_jsdoc_comment(Some(doc.comment())));

    let mut sentence = text.split_whitespace().collect::<Vec<_>>().join(" ");

    for (index, ch) in sentence.char_indices() {
        let end = index + ch.len_utf8();
        if matches!(ch, '。' | '！' | '？') || (matches!(ch, '.' | '!' | '?') && sentence[end..].starts_with(' ')) {
            sentence.truncate(end);
            break;
        }
    }

    if sentence.chars().count() > 120 {
        sentence = sentence.chars().take(117).collect();
        sentence.push_str("...");
    }

    (!sentence.is_empty()).then_some(sentence)
}
