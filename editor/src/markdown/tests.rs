use super::*;

#[test]
fn displays_common_markdown_and_reveals_only_touched_constructs() {
    let source =
        "# Заголовок ##\r\n\r\n**жирный** и [ссылка](url)\r\n- [ ] дело\r\n- [x] готово\r\n";
    let view = Preview::new(source, Reveal::None).unwrap();
    assert_eq!(
        view.text(),
        "Заголовок\n\nжирный и ссылка\n• ☐ дело\n• ☑ готово\n"
    );
    assert!(
        view.decorations()
            .iter()
            .any(|d| d.kind == DecorationKind::Heading(1))
    );
    assert!(
        view.decorations()
            .iter()
            .any(|d| d.kind == DecorationKind::Link("url".into()))
    );

    let word = source.find("жирный").unwrap();
    let revealed = Preview::new(source, Reveal::Source(word..word)).unwrap();
    assert_eq!(
        revealed.text(),
        "Заголовок\n\n**жирный** и ссылка\n• ☐ дело\n• ☑ готово\n"
    );
    let at = revealed.visible_position(word).unwrap();
    assert_eq!(&revealed.text()[at..at + "жирный".len()], "жирный");
    assert_eq!(Preview::new(source, Reveal::All).unwrap().text(), source);
}

#[test]
fn an_unformatted_revealed_caret_edits_source_syntax_literally() {
    let source = "one\r\n";
    let active = Preview::new(source, Reveal::Source(0..0)).unwrap();
    assert_eq!(
        active.replace(0..0, "# ").unwrap().apply(source).unwrap(),
        "# one\r\n"
    );
    let passive = Preview::new(source, Reveal::None).unwrap();
    assert_eq!(
        passive.replace(0..0, "# ").unwrap().apply(source).unwrap(),
        "\\# one\r\n"
    );
}

#[test]
fn edits_a_single_source_span_and_preserves_every_other_byte() {
    let source = "# head ##\r\n\r\n**один** \\* &amp;\r\n\r\n[id]: https://example.test\r\n";
    let preview = Preview::new(source, Reveal::None).unwrap();
    let at = preview.text().find("один").unwrap();
    let tx = preview.replace(at..at + "один".len(), "два").unwrap();
    let start = source.find("один").unwrap();
    assert_eq!(
        tx.edits(),
        &[SourceEdit {
            range: start..start + "один".len(),
            expected: "один".into(),
            replacement: "два".into(),
        }]
    );
    assert_eq!(tx.apply(source).unwrap(), source.replacen("один", "два", 1));
    assert_eq!(tx.apply(&format!("{source} ")), Err(Error::StaleSource));
    assert_eq!(
        preview.replace(at..preview.text().find('*').unwrap() + 1, "x"),
        Err(Error::HiddenSyntax)
    );
}

#[test]
fn escaping_maps_only_the_escape_or_entity_and_checks_graphemes_and_crlf() {
    let source = "e&#769; \\*word \\! &amp; 👩‍💻\r\nnext";
    let preview = Preview::new(source, Reveal::None).unwrap();
    assert_eq!(preview.text(), "e\u{301} *word ! & 👩‍💻\nnext");
    assert_eq!(preview.source_selection(1..1), Err(Error::SplitGrapheme));
    let star = preview.text().find('*').unwrap();
    let edit = preview.replace(star..star + 1, "x").unwrap();
    assert_eq!(edit.edits()[0].expected, "\\*");
    let tail = preview.text().find("word").unwrap();
    let edit = preview.replace(tail..tail + 4, "term").unwrap();
    assert_eq!(edit.edits()[0].expected, "word");
    let amp = preview.text().find('&').unwrap();
    assert_eq!(
        preview.replace(amp..amp + 1, "and").unwrap().edits()[0].expected,
        "&amp;"
    );
    let woman = preview.text().find('👩').unwrap();
    assert_eq!(
        preview.replace(woman..woman + '👩'.len_utf8(), ""),
        Err(Error::SplitGrapheme)
    );
    let p = source.find('\n').unwrap();
    assert!(matches!(
        Preview::new(source, Reveal::Source(p..p)),
        Err(Error::SplitGrapheme)
    ));
    let next = preview.text().find("next").unwrap();
    assert_eq!(
        preview.replace(next..next, "one\ntwo ").unwrap().edits()[0].replacement,
        "one\r\ntwo "
    );
}

#[test]
fn protects_opaque_data_but_allows_deliberate_source_edits() {
    for source in [
        "---\nkind: note\n---\n\nHello",
        "| one | two |\n| --- | --- |\n| x | y |",
        "~~~rust\r\n**not markdown**\r\n~~~",
        "![caption](path)",
        "[ref]: <https://example.test>\n\n[ref]",
        "<div>\nx\n</div>",
    ] {
        let view = Preview::new(source, Reveal::None).unwrap();
        let opaque = view
            .spans()
            .iter()
            .find(|s| s.kind == SpanKind::Opaque)
            .expect(source);
        let before = opaque.visible.start;
        assert_eq!(
            view.replace(before..opaque.visible.end, "x"),
            Err(Error::Opaque),
            "{source}"
        );
        let at = opaque.source.start;
        let revealed = Preview::new(source, Reveal::Source(at..at)).unwrap();
        let at = revealed.visible_position(at).unwrap();
        let target = revealed.replace(at..at, "#").unwrap();
        assert_eq!(target.edits()[0].replacement, "#", "{source}");
    }
}

#[test]
fn commands_transform_only_selected_source_positions() {
    let source = "абзац\r\nещё один\r\n\r\nследующий";
    let word = 0.."абзац".len();
    let edit = command(source, word, Command::Bold).unwrap();
    let bold = edit.apply(source).unwrap();
    assert_eq!(bold, "**абзац**\r\nещё один\r\n\r\nследующий");
    assert_eq!(
        command(&bold, edit.selection(), Command::Bold)
            .unwrap()
            .apply(&bold)
            .unwrap(),
        source
    );
    let list = command(
        source,
        0..source.find("\r\n\r\n").unwrap() + 2,
        Command::OrderedList,
    )
    .unwrap()
    .apply(source)
    .unwrap();
    assert_eq!(list, "1. абзац\r\n2. ещё один\r\n\r\nследующий");
    let headed = command(source, 0..0, Command::Heading(2))
        .unwrap()
        .apply(source)
        .unwrap();
    assert_eq!(headed, format!("## {source}"));
    let task = command(source, 0..0, Command::ToggleTask)
        .unwrap()
        .apply(source)
        .unwrap();
    let checked = command(&task, 0..0, Command::ToggleTask).unwrap();
    assert_eq!(checked.edits()[0].expected, " ");
    assert_eq!(checked.apply(&task).unwrap(), format!("- [x] {source}"));
    let inline = "x`a`y";
    assert_eq!(
        command(inline, 1..4, Command::InlineCode)
            .unwrap()
            .apply(inline)
            .unwrap(),
        "x`` `a` ``y"
    );
    assert_eq!(
        command(
            "text",
            0..4,
            Command::Link {
                destination: "a b".into()
            }
        )
        .unwrap()
        .apply("text")
        .unwrap(),
        "[text](<a b>)"
    );
    let fence = command(source, 0..0, Command::CodeBlock { info: "txt".into() })
        .unwrap()
        .apply(source)
        .unwrap();
    assert_eq!(fence, "```txt\r\nабзац\r\n```\r\nещё один\r\n\r\nследующий");
}

#[test]
fn nested_lists_quotes_and_fences_keep_the_task_address() {
    let source = "2. first\r\n   - [x] nested\r\n1. second\r\n\r\n> ~~~\r\n> - [ ] literal\r\n> ~~~\r\n> - [ ] task";
    let view = Preview::new(source, Reveal::None).unwrap();
    assert!(
        view.text()
            .starts_with("2. first\n   • ☑ nested\n3. second")
    );
    assert!(
        view.decorations()
            .iter()
            .any(|d| matches!(d.kind, DecorationKind::ListItem { depth: 2, .. }))
    );
    let inside = source.find("literal").unwrap();
    assert_eq!(
        command(source, inside..inside, Command::ToggleTask),
        Err(Error::Opaque)
    );
    let task = source.find("task").unwrap();
    assert_eq!(
        command(source, task..task, Command::ToggleTask)
            .unwrap()
            .apply(source)
            .unwrap(),
        source.replace("[ ] task", "[x] task")
    );
}

#[test]
fn opaque_dialect_extensions_and_reference_links_share_original_offsets() {
    let source = "+++\r\nx = 2\r\n+++\r\n\r\n[[dest|имя]] и $x_1$  \r\n[x][ref]\r\n\r\n[ref]: <https://example.test>";
    let p = Preview::new(source, Reveal::None).unwrap();
    assert!(p.text().contains("имя и $x_1$\nx"));
    for dest in ["dest", "https://example.test"] {
        assert!(
            p.decorations()
                .iter()
                .any(|d| d.kind == DecorationKind::Link(dest.into()))
        );
    }
    let at = p.text().find("$x").unwrap();
    assert_eq!(p.replace(at..at + 2, ""), Err(Error::Opaque));
    assert_eq!(Preview::new(source, Reveal::All).unwrap().text(), source);
}

#[test]
#[ignore = "release-mode timing of a single source edit and its formatted projection"]
fn preview_edit_latency() {
    use std::{hint::black_box, time::Instant};
    let mut source =
        "# Пример\r\n\r\nТекст **жирный**.\r\n\r\n~~~json\r\n{\"n\":2}\r\n~~~\r\n\r\n".repeat(1600);
    source.truncate(source.floor_char_boundary(100 * 1024));
    while source.len() < 100 * 1024 {
        source.push(' ');
    }
    let offset = source.find(":2").unwrap() + 1;
    let mut times = Vec::new();
    for i in 0..65 {
        let start = Instant::now();
        source.replace_range(offset..offset + 1, if i % 2 == 0 { "3" } else { "2" });
        black_box(Preview::new(&source, Reveal::None).unwrap());
        if i > 0 {
            times.push(start.elapsed());
        }
    }
    times.sort();
    println!(
        "100 KiB, 64 edits, edit through formatted Markdown projection p95 {:?}",
        times[60]
    );
}
