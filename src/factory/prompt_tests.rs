use super::{PromptTemplate, PromptValues};

fn values() -> PromptValues {
    PromptValues {
        ticket: "01TICKET".into(),
        slug: "vh-abc".into(),
        title: "Fix {slug} }}".into(),
        repo: "/repo".into(),
        worktree: "/repo/.manyhands/worktrees/01TICKET".into(),
        agent: "reviewer".into(),
        worker: "worker-1".into(),
    }
}

/// A row: its label, a template, and its rendering or the `key` of each problem.
type Row<'a> = (&'a str, &'a str, Result<&'a str, Vec<&'a str>>);

#[test]
fn placeholders_render_and_refuse() {
    // Each row: a template, then the rendering, or the `key` of each problem.
    let rows: Vec<Row<'_>> = vec![
        ("ticket", "{ticket}", Ok("01TICKET")),
        ("slug", "{slug}", Ok("vh-abc")),
        (
            "title, whose braces are not expanded again",
            "{title}",
            Ok("Fix {slug} }}"),
        ),
        ("repo", "{repo}", Ok("/repo")),
        (
            "worktree",
            "{worktree}",
            Ok("/repo/.manyhands/worktrees/01TICKET"),
        ),
        ("agent", "{agent}", Ok("reviewer")),
        ("worker", "{worker}", Ok("worker-1")),
        (
            "all of them in text",
            "{agent} {worker}: {ticket} ({slug}, {title}) in {worktree} of {repo}.\n",
            Ok(
                "reviewer worker-1: 01TICKET (vh-abc, Fix {slug} }}) in /repo/.manyhands/worktrees/01TICKET of /repo.\n",
            ),
        ),
        (
            "the same one twice",
            "{ticket}{ticket}",
            Ok("01TICKET01TICKET"),
        ),
        ("no placeholder", "plain text", Ok("plain text")),
        ("an empty template", "", Ok("")),
        ("an open brace doubled", "a {{ b", Ok("a { b")),
        ("a close brace doubled", "a }} b", Ok("a } b")),
        ("a doubled pair around a name", "{{ticket}}", Ok("{ticket}")),
        (
            "a doubled open before a real one",
            "{{{ticket}",
            Ok("{01TICKET"),
        ),
        (
            "a real one before a doubled close",
            "{ticket}}}",
            Ok("01TICKET}"),
        ),
        ("an unknown name", "x {nope} y", Err(vec!["{nope}"])),
        ("an empty name", "{}", Err(vec!["{}"])),
        ("a name with a space", "{ticket }", Err(vec!["{ticket }"])),
        ("the wrong case", "{Ticket}", Err(vec!["{Ticket}"])),
        ("a lone open brace", "a { b", Err(vec!["{"])),
        ("a lone close brace", "a } b", Err(vec!["}"])),
        ("an unterminated name", "go {ticket", Err(vec!["{ticket"])),
        ("an open brace at the end", "end {", Err(vec!["{"])),
        ("a close brace at the end", "end }", Err(vec!["}"])),
        ("a triple close brace", "a }}} b", Err(vec!["}"])),
        (
            "several faults are all reported, in order",
            "{nope} then } and {ticket then {agent}",
            Err(vec!["{nope}", "}", "{ticket"]),
        ),
    ];
    let mut failures = Vec::new();
    for (label, template, expected) in rows {
        let parsed = PromptTemplate::parse(template);
        let found = match (&parsed, &expected) {
            (Ok(template), Ok(want)) => (template.render(&values()) == *want)
                .then_some(())
                .ok_or_else(|| format!("{label}: rendered {:?}", template.render(&values()))),
            (Err(problems), Err(keys)) => {
                let got: Vec<_> = problems
                    .iter()
                    .map(|problem| {
                        assert_eq!(problem.code.as_str(), "invalid_placeholder", "{label}");
                        problem.key.as_deref().unwrap_or("")
                    })
                    .collect();
                (got == *keys)
                    .then_some(())
                    .ok_or_else(|| format!("{label}: problem keys {got:?}"))
            }
            (Ok(_), Err(_)) => Err(format!("{label}: parsed, wanted problems")),
            (Err(problems), Ok(_)) => Err(format!("{label}: refused {problems:?}")),
        };
        if let Err(message) = found {
            failures.push(message);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
