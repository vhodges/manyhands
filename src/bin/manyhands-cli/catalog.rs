#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// Available, with the Cycle that delivered it.
    Available(&'static str),
    #[cfg_attr(not(test), allow(dead_code))]
    Planned(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputRule {
    Required,
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Read,
    /// A read that can ask to unlock a key: `host observe`.
    UnlockingRead,
    Mutation {
        confirmed: bool,
        input: InputRule,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoRule {
    Required,
    Refused,
}

#[derive(Debug, Clone, Copy)]
pub struct OptionSpec {
    pub name: &'static str,
    pub value: Option<&'static str>,
    pub required: bool,
    pub summary: &'static str,
    /// The option may be given more than once, and each value counts.
    pub repeatable: bool,
}

#[derive(Debug)]
pub struct CommandSpec {
    pub resource: &'static str,
    pub verb: &'static str,
    pub summary: &'static str,
    pub availability: Availability,
    pub repo: Option<RepoRule>,
    pub options: &'static [OptionSpec],
    pub kind: Kind,
}

impl CommandSpec {
    pub fn delivered_by(&self) -> &'static str {
        match self.availability {
            Availability::Available(cycle) | Availability::Planned(cycle) => cycle,
        }
    }

    pub fn prompts(&self) -> bool {
        matches!(self.kind, Kind::Mutation { .. } | Kind::UnlockingRead)
    }
}

pub const REPOSITORY_VALUES: &[&str] = &["required", "refused"];

const fn option(
    name: &'static str,
    value: Option<&'static str>,
    required: bool,
    summary: &'static str,
) -> OptionSpec {
    OptionSpec {
        name,
        value,
        required,
        summary,
        repeatable: false,
    }
}

/// `spec`, given more than once.
const fn repeatable(spec: OptionSpec) -> OptionSpec {
    OptionSpec {
        repeatable: true,
        ..spec
    }
}

const SKILLS_SOURCE: OptionSpec = option(
    "--source",
    Some("dir"),
    false,
    "The directory that holds the skills. Default: skills/ next to the executable, Resources/skills of the macOS app, or skills/ of the invocation directory or one above it.",
);
const SKILLS_DEST: OptionSpec = option(
    "--dest",
    Some("dir"),
    false,
    "The directory to install into or compare with, relative to the invocation directory. Give this or --target.",
);
const SKILLS_TARGET: OptionSpec = option(
    "--target",
    Some("harness"),
    false,
    "The harness whose skills directory is meant: claude (.claude/skills) or agents (.agents/skills). Give this or --dest.",
);
const SKILLS_SCOPE: OptionSpec = option(
    "--scope",
    Some("scope"),
    false,
    "With --target: project (under the invocation directory, the default) or user (under the home directory).",
);
const SKILLS_CONFIRM: OptionSpec = option(
    "--confirm",
    None,
    false,
    "Write the installation. Without it, show what would change and write nothing.",
);
const REPO: OptionSpec = option(
    "--repo",
    Some("path"),
    true,
    "Repository path, relative to the invocation directory.",
);
const ID: OptionSpec = option("--id", Some("ULID"), true, "Canonical item ULID.");
const NAME: OptionSpec = option(
    "--name",
    Some("name"),
    true,
    "The name: an agent's (the stem of its file under .manyhands/factory/agents/) or a queue's.",
);
const DIGEST: OptionSpec = option(
    "--digest",
    Some("digest"),
    false,
    "The digest of the waiting definition files to approve, as the listing shows it: 64 lowercase hexadecimal characters.",
);
const KEY_PATH: OptionSpec = option(
    "--key",
    Some("path"),
    false,
    "The private key file the factory registers as its shared key and selects.",
);
const DRY_RUN: OptionSpec = option(
    "--dry-run",
    None,
    false,
    "Run one tick, record what it sees, write no dispatcher state and tell nobody, then stop.",
);
const ONCE: OptionSpec = option(
    "--once",
    None,
    false,
    "Run until one run that reached the host has ended, then stop.",
);
const UNTIL_IDLE: OptionSpec = option(
    "--until-idle",
    None,
    false,
    "Run until nothing is left to do, then stop.",
);
const NOW: OptionSpec = option(
    "--now",
    None,
    false,
    "Stop as stop does, and end the runs in progress, each with a grace of 60 seconds.",
);
const WATCH: OptionSpec = option(
    "--watch",
    None,
    false,
    "Keep showing the status as it changes, until interrupted.",
);
const FACTORY_TICKET: OptionSpec = option(
    "--id",
    Some("ticket"),
    false,
    "Show one ticket's holder, marks, counted runs and runs in the factory.",
);
const CLEAR_TICKET: OptionSpec = option(
    "--id",
    Some("ticket"),
    true,
    "The ticket whose flag, park, stuck mark and waiting runs in the factory's store are to be cleared: its canonical ULID.",
);
const ABANDON_TICKET: OptionSpec = option(
    "--id",
    Some("ticket"),
    true,
    "The ticket whose stopped close in the factory is to be ended: its canonical ULID.",
);
const ABANDON_CONFIRM: OptionSpec = option(
    "--confirm",
    None,
    false,
    "End the close and put the clone back. Without it, show what would change and write nothing.",
);
const HARNESS: OptionSpec = option(
    "--harness",
    Some("name"),
    true,
    "The harness to sign in: a built-in's name or a [harness.<name>] table of factory.toml that has a login.",
);
const RESUME_HARNESS: OptionSpec = option(
    "--harness",
    Some("name"),
    true,
    "The harness whose agents are paused for a refused login: a name as factory status shows it.",
);
const WORKER: OptionSpec = option(
    "--worker",
    Some("name"),
    false,
    "Follow this worker's run, as factory.toml names it: the run in progress, else its latest.",
);
const KEY_ID: OptionSpec = option("--key-id", Some("ULID"), true, "Canonical key ULID.");
pub const OPERATION_ID: OptionSpec = option(
    "--operation-id",
    Some("ULID"),
    true,
    "Canonical operation ULID.",
);
pub const INPUT: OptionSpec = option(
    "--input",
    Some("file|-"),
    false,
    "Read one JSON input object from a file or stdin (-).",
);
const RESOLVE_AS: OptionSpec = option(
    "--as",
    Some("publish|release"),
    true,
    "The choice for a context whose publication history is unknown.",
);
pub const REQUEST_ID: OptionSpec = option(
    "--request-id",
    Some("ULID"),
    false,
    "Canonical request ULID.",
);
const TOKEN: OptionSpec = option(
    "--token",
    Some("token"),
    false,
    "A conflict path's token, to read its sides. Needs --json.",
);
pub const PREPARE: OptionSpec = option(
    "--prepare",
    None,
    false,
    "Prepare a confirmation preview without executing the mutation.",
);
pub const CONFIRM: OptionSpec = option(
    "--confirm",
    Some("ULID"),
    false,
    "Execute with a prepared confirmation ULID.",
);
const STATUS: OptionSpec = repeatable(option(
    "--status",
    Some("text"),
    false,
    "Filter by exact status text; repeatable; any of.",
));
const TYPE: OptionSpec = repeatable(option(
    "--type",
    Some("text"),
    false,
    "Filter by exact type text; repeatable; any of.",
));
const PROJECT: OptionSpec = repeatable(option(
    "--project",
    Some("text"),
    false,
    "Filter by exact project text; repeatable; any of.",
));
const TEAM: OptionSpec = repeatable(option(
    "--team",
    Some("text"),
    false,
    "Filter by exact team text; repeatable; any of.",
));
const QUEUE: OptionSpec = repeatable(option(
    "--queue",
    Some("text"),
    false,
    "Filter by exact queue text; repeatable; any of; conflicts with --no-queue.",
));
const NO_QUEUE: OptionSpec = option(
    "--no-queue",
    None,
    false,
    "Only tickets with no queue; conflicts with --queue.",
);
const ASSIGNEE: OptionSpec = repeatable(option(
    "--assignee",
    Some("text"),
    false,
    "Filter by exact assignee text; repeatable; any of; conflicts with --no-assignee.",
));
const NO_ASSIGNEE: OptionSpec = option(
    "--no-assignee",
    None,
    false,
    "Only tickets with no assignee; conflicts with --assignee.",
);
const PRIORITY: OptionSpec = repeatable(option(
    "--priority",
    Some("number"),
    false,
    "Filter by priority, a whole number from 0 to 2147483647; repeatable; any of.",
));
const METADATA: OptionSpec = repeatable(option(
    "--metadata",
    Some("key[=value]"),
    false,
    "Filter by an extra front-matter field; repeatable; all must match.",
));
const SLUG: OptionSpec = option(
    "--slug",
    Some("code"),
    false,
    "Filter by short code, passed through unchanged.",
);
const SHOW: &[OptionSpec] = &[
    REPO,
    OptionSpec {
        required: false,
        ..ID
    },
    option(
        "--path",
        Some("path"),
        false,
        "Repository-relative path; use exactly one of --id or --path.",
    ),
    option(
        "--context",
        Some("path"),
        false,
        "Context worktree path; requires --path.",
    ),
];
const FILTER: &[OptionSpec] = &[
    REPO,
    STATUS,
    TYPE,
    PROJECT,
    TEAM,
    QUEUE,
    NO_QUEUE,
    ASSIGNEE,
    NO_ASSIGNEE,
    PRIORITY,
    METADATA,
];
const TICKET_LIST: &[OptionSpec] = &[
    REPO,
    STATUS,
    TYPE,
    PROJECT,
    TEAM,
    QUEUE,
    NO_QUEUE,
    ASSIGNEE,
    NO_ASSIGNEE,
    PRIORITY,
    METADATA,
    option(
        "--closure",
        Some("open|closed|closing|all"),
        false,
        "Filter by closure state (default: all).",
    ),
    SLUG,
    option(
        "--ready",
        None,
        false,
        "Only ready tickets; conflicts with --blocked.",
    ),
    option(
        "--blocked",
        None,
        false,
        "Only blocked tickets; conflicts with --ready.",
    ),
    option(
        "--order",
        Some("changed|priority"),
        false,
        "Order the list by latest change, or by priority and then ID (default: changed).",
    ),
];
const DEPS: &[OptionSpec] = &[
    REPO,
    ID,
    option(
        "--direction",
        Some("down|up|both"),
        false,
        "Dependency traversal direction (default: down).",
    ),
    option(
        "--depth",
        Some("n"),
        false,
        "Maximum traversal depth as an unsigned 32-bit integer.",
    ),
];

const fn available(
    resource: &'static str,
    verb: &'static str,
    summary: &'static str,
    repo: RepoRule,
    options: &'static [OptionSpec],
) -> CommandSpec {
    CommandSpec {
        resource,
        verb,
        summary,
        availability: Availability::Available("C1"),
        repo: Some(repo),
        options,
        kind: Kind::Read,
    }
}

/// No verb is planned once C5 is bound (R-8), and this mechanism stays for a
/// later Cycle's. Tests read it through `PLANNED`.
#[cfg(test)]
const fn planned(
    resource: &'static str,
    verb: &'static str,
    summary: &'static str,
    cycle: &'static str,
) -> CommandSpec {
    CommandSpec {
        resource,
        verb,
        summary,
        availability: Availability::Planned(cycle),
        repo: None,
        options: &[],
        kind: Kind::Read,
    }
}

/// The one planned verb there is: no command, only what tests pin of the
/// mechanism. It is in no catalog.
#[cfg(test)]
pub const PLANNED: CommandSpec = planned("poll", "future", "A planned verb.", "C9");

use RepoRule::{Refused, Required};
/// A repository mutation that takes no input.
const MUTATION_NO_INPUT: &[OptionSpec] = &[REPO, REQUEST_ID, PREPARE, CONFIRM];
const MUTATION_INPUT: &[OptionSpec] = &[
    REPO,
    OptionSpec {
        required: true,
        ..INPUT
    },
    REQUEST_ID,
    PREPARE,
    CONFIRM,
];

/// What `repo enable` takes: the mutation's input options and the one flag
/// that registers with publication off.
const REPO_ENABLE: &[OptionSpec] = &[
    REPO,
    OptionSpec {
        required: true,
        ..INPUT
    },
    REQUEST_ID,
    PREPARE,
    CONFIRM,
    option(
        "--local-only",
        None,
        false,
        "Register with publication off: nothing is published, synchronized or polled.",
    ),
];

/// The approved command catalog, ordered by delivering Cycle.
pub const COMMANDS: &[CommandSpec] = &[
    available(
        "repo",
        "list",
        "List registered repositories.",
        Refused,
        &[],
    ),
    available(
        "repo",
        "inspect",
        "Inspect a repository, including an unregistered one.",
        Required,
        &[REPO],
    ),
    available(
        "repo",
        "identity",
        "Show repository identity.",
        Required,
        &[REPO],
    ),
    available(
        "remote",
        "list",
        "List redacted repository remotes.",
        Required,
        &[REPO],
    ),
    available("key", "list", "List registered keys.", Refused, &[]),
    available("key", "show", "Show key metadata.", Refused, &[KEY_ID]),
    available(
        "key",
        "public",
        "Print public key text.",
        Refused,
        &[KEY_ID],
    ),
    available("host", "list", "List stored host pins.", Refused, &[]),
    available(
        "host",
        "inspect",
        "Inspect a stored host pin.",
        Refused,
        &[option(
            "--authority",
            Some("host[:port]"),
            true,
            "Host or bracketed IPv6 address, with optional port (default: 22).",
        )],
    ),
    available(
        "document",
        "list",
        "List documents.",
        Required,
        &[REPO, METADATA],
    ),
    available(
        "document",
        "show",
        "Show a document by ID or path.",
        Required,
        SHOW,
    ),
    available(
        "folder",
        "list",
        "List document folders.",
        Required,
        &[REPO],
    ),
    available(
        "ticket",
        "list",
        "List tickets, open and closed unless filtered.",
        Required,
        TICKET_LIST,
    ),
    available(
        "ticket",
        "show",
        "Show a ticket by ID or path.",
        Required,
        SHOW,
    ),
    available("ticket", "ready", "List ready tickets.", Required, FILTER),
    available(
        "ticket",
        "blocked",
        "List blocked tickets and their reasons.",
        Required,
        FILTER,
    ),
    available(
        "ticket",
        "deps",
        "Show ticket dependencies.",
        Required,
        DEPS,
    ),
    available(
        "ticket",
        "children",
        "List child tickets.",
        Required,
        &[REPO, ID],
    ),
    available(
        "ticket",
        "cycles",
        "List ticket relationship cycles.",
        Required,
        &[REPO],
    ),
    available(
        "ticket",
        "plan",
        "Show ticket execution batches.",
        Required,
        FILTER,
    ),
    available(
        "ticket",
        "critical-path",
        "Show the ticket critical path.",
        Required,
        &[REPO],
    ),
    available(
        "ticket",
        "find",
        "Find tickets by short code.",
        Required,
        &[
            REPO,
            OptionSpec {
                required: true,
                ..SLUG
            },
        ],
    ),
    available(
        "comment",
        "list",
        "List comments for an item.",
        Required,
        &[REPO, ID],
    ),
    available("index", "status", "Show index status.", Required, &[REPO]),
    available("poll", "status", "Show polling status.", Required, &[REPO]),
    available(
        "operation",
        "list",
        "List repository operations.",
        Required,
        &[REPO],
    ),
    available(
        "operation",
        "show",
        "Show a repository operation.",
        Required,
        &[REPO, OPERATION_ID],
    ),
    available("id", "new", "Generate a new item ID.", Refused, &[]),
    CommandSpec {
        resource: "repo",
        verb: "create",
        summary: "Create a repository.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "repo",
        verb: "enable",
        summary: "Enable Manyhands in a repository.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: REPO_ENABLE,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "repo",
        verb: "remove",
        summary: "Remove a repository registration.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "repo",
        verb: "setup-cancel",
        summary: "Cancel the repository's pending setup.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "repo",
        verb: "identity-set",
        summary: "Set repository identity.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "remote",
        verb: "add",
        summary: "Add a repository remote.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "remote",
        verb: "remove",
        summary: "Remove a repository remote.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "remote",
        verb: "select",
        summary: "Select a repository remote.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "key",
        verb: "generate",
        summary: "Generate a key.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "key",
        verb: "import",
        summary: "Import a key.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "key",
        verb: "select",
        summary: "Select a key for a repository.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[KEY_ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "key",
        verb: "clear",
        summary: "Clear a repository's selected key.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "key",
        verb: "remove",
        summary: "Remove a key registration.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[KEY_ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "key",
        verb: "delete",
        summary: "Delete a key.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[KEY_ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "host",
        verb: "approve",
        summary: "Approve a host pin.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: &[
            REPO,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "host",
        verb: "replace",
        summary: "Replace a host pin.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: &[
            REPO,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "host",
        verb: "observe",
        summary: "Observe a host key.",
        availability: Availability::Available("C2"),
        repo: Some(Required),
        options: &[
            REPO,
            option(
                "--authority",
                Some("host[:port]"),
                false,
                "Select a publication remote authority to observe.",
            ),
        ],
        kind: Kind::UnlockingRead,
    },
    CommandSpec {
        resource: "request",
        verb: "show",
        summary: "Show a request.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[OptionSpec {
            required: true,
            ..REQUEST_ID
        }],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "request",
        verb: "cancel",
        summary: "Cancel a request.",
        availability: Availability::Available("C2"),
        repo: Some(Refused),
        options: &[OptionSpec {
            required: true,
            ..REQUEST_ID
        }],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "folder",
        verb: "create",
        summary: "Create a document folder.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "document",
        verb: "create",
        summary: "Create a document.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "document",
        verb: "save",
        summary: "Save a document.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: &[
            REPO,
            ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "document",
        verb: "move",
        summary: "Move a document.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: &[
            REPO,
            ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "document",
        verb: "repair",
        summary: "Repair a document.",
        availability: Availability::Available("C3"),
        repo: Some(RepoRule::Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "ticket",
        verb: "create",
        summary: "Create a ticket.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "ticket",
        verb: "save",
        summary: "Save a ticket.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: &[
            REPO,
            ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "ticket",
        verb: "repair",
        summary: "Repair a ticket.",
        availability: Availability::Available("C3"),
        repo: Some(RepoRule::Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "ticket",
        verb: "slug-assign",
        summary: "Assign a ticket short code.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: &[
            REPO,
            ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "index",
        verb: "refresh",
        summary: "Refresh the index.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "index",
        verb: "rebuild",
        summary: "Rebuild the index.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "path",
        verb: "observe",
        summary: "Observe a path for authoring or repair.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: &[
            REPO,
            option(
                "--path",
                Some("path"),
                true,
                "Repository-relative path to observe.",
            ),
            option(
                "--context",
                Some("path"),
                false,
                "Context worktree path; the repository root when omitted.",
            ),
        ],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "ticket",
        verb: "check",
        summary: "Check ticket relationships.",
        availability: Availability::Available("C3"),
        repo: Some(Required),
        options: &[
            REPO,
            ID,
            option(
                "--deps",
                Some("ULID,..."),
                false,
                "Proposed dependencies, comma-separated; give once.",
            ),
            option("--parent", Some("ULID"), false, "Proposed parent."),
        ],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "comment",
        verb: "add",
        summary: "Add a comment.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[
            REPO,
            ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "item",
        verb: "sync",
        summary: "Synchronize an item.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[REPO, ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "repo",
        verb: "sync",
        summary: "Synchronize a repository.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "item",
        verb: "republish",
        summary: "Republish a deleted item branch.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[REPO, ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "item",
        verb: "resolve-history",
        summary: "Record a context whose publication history is unknown as never published.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, ID, RESOLVE_AS, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "remote",
        verb: "history",
        summary: "Poll the publication remote and list the contexts whose publication history is unknown.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO],
        kind: Kind::UnlockingRead,
    },
    CommandSpec {
        resource: "remote",
        verb: "resolve-history",
        summary: "Clear the repository's lost-history flag once no context reads unknown.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "conflict",
        verb: "show",
        summary: "Show a conflict.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[REPO, OPERATION_ID],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "conflict",
        verb: "resolve",
        summary: "Resolve a conflict.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[
            REPO,
            OPERATION_ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "conflict",
        verb: "abandon",
        summary: "Give up a conflict.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[REPO, OPERATION_ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "operation",
        verb: "resume",
        summary: "Resume an operation.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[REPO, OPERATION_ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "operation",
        verb: "abandon",
        summary: "Abandon an operation.",
        availability: Availability::Available("C4"),
        repo: Some(Required),
        options: &[REPO, OPERATION_ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "document",
        verb: "promote",
        summary: "Promote a document.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "ticket",
        verb: "close",
        summary: "Close a ticket.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "ticket",
        verb: "withdraw-closure",
        summary: "Withdraw a ticket's closure from its branch.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "poll",
        verb: "once",
        summary: "Poll a repository once.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[
            REPO,
            REQUEST_ID,
            PREPARE,
            CONFIRM,
            option(
                "--retire-completed",
                None,
                false,
                "Explicitly retire proven-safe completed contexts in this live pass only.",
            ),
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "poll",
        verb: "configure",
        summary: "Configure polling.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "poll",
        verb: "pause",
        summary: "Pause polling.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "poll",
        verb: "resume",
        summary: "Resume polling.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_NO_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "context",
        verb: "retire",
        summary: "Retire a proven-safe completed local context, after a fresh remote observation.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[
            REPO,
            option(
                "--kind",
                Some("ticket|document"),
                true,
                "Kind of the completed context.",
            ),
            ID,
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "context",
        verb: "materialize",
        summary: "Create an item's worktree from its existing local branch.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "context",
        verb: "cleanup",
        summary: "Retire the context of an item whose work reached the primary another way, and delete its remote branch.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, ID, REQUEST_ID, PREPARE, CONFIRM],
        kind: Kind::Mutation {
            confirmed: true,
            input: InputRule::Refused,
        },
    },
    CommandSpec {
        resource: "context",
        verb: "observe-local",
        summary: "Observe an item's context for a local synchronization.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, ID],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "context",
        verb: "show-local",
        summary: "Show a local synchronization, or a conflict's sides with --token and --json.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, OPERATION_ID, TOKEN],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "context",
        verb: "sync-local",
        summary: "Bring primary into an item's context, locally.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[
            REPO,
            ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "context",
        verb: "resolve-local",
        summary: "Resolve a local synchronization's conflict with a source for each path.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[
            REPO,
            OPERATION_ID,
            OptionSpec {
                required: true,
                ..INPUT
            },
            REQUEST_ID,
            PREPARE,
            CONFIRM,
        ],
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "agent",
        verb: "add",
        summary: "Commit a new agent definition to the primary branch.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "agent",
        verb: "save",
        summary: "Commit a change to an agent definition on the primary branch.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "queue",
        verb: "add",
        summary: "Commit a new queue to the workflow on the primary branch.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "queue",
        verb: "save",
        summary: "Commit a change to a queue of the workflow on the primary branch.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: MUTATION_INPUT,
        kind: Kind::Mutation {
            confirmed: false,
            input: InputRule::Required,
        },
    },
    CommandSpec {
        resource: "agent",
        verb: "list",
        summary: "List the factory's definition files at the primary branch, each marked published or not, with the repository's governance.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "agent",
        verb: "show",
        summary: "Show one agent definition at the primary branch, with the observation agent save takes.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO, NAME],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "agent",
        verb: "check",
        summary: "Check the factory's definition files at the primary branch and report every problem and the repository's governance.",
        availability: Availability::Available("C5"),
        repo: Some(Required),
        options: &[REPO],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "queue",
        verb: "list",
        summary: "List the queues the workflows declare or open tickets name, over every registered repository.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "queue",
        verb: "show",
        summary: "Show a queue's open tickets from every registered repository in ready order, with its owners.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[NAME],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "approve",
        summary: "List the factory's definition files waiting for approval, each with its diff, or approve the ones with a digest.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[DIGEST],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "setup",
        summary: "Set the factory up: its directory, its configuration template, the checks of each repository's clone, the host and the CI rule.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[KEY_PATH],
        kind: Kind::UnlockingRead,
    },
    CommandSpec {
        resource: "factory",
        verb: "run",
        summary: "Run the factory's dispatcher in the foreground, polling the repositories and writing one event per line, until it is stopped.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[DRY_RUN, ONCE, UNTIL_IDLE],
        kind: Kind::UnlockingRead,
    },
    CommandSpec {
        resource: "factory",
        verb: "stop",
        summary: "Ask the running dispatcher to stop after the tick in progress; with --now, also end the runs in progress.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[NOW],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "status",
        summary: "Show the factory: its repositories, workers, pauses, notices told and whether a dispatcher is running.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[WATCH, FACTORY_TICKET],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "check",
        summary: "Start a scratch worker's sandboxes on this machine and report, check by check, whether the sandbox hides the host, whether the Nix daemon is trusted, and whether each harness's program starts in a sandbox and its login is kept and sound.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "login",
        summary: "Sign a harness in, at this terminal and in a login sandbox, and keep its login for the factory's runs.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[HARNESS],
        kind: Kind::UnlockingRead,
    },
    CommandSpec {
        resource: "factory",
        verb: "clear",
        summary: "List what can be cleared of a ticket in the factory's store and record a request for the running dispatcher to clear it.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[CLEAR_TICKET],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "abandon-close",
        summary: "End a close the dispatcher stopped after its checkpoint, without merging what moved, and put the factory's clone back to the tips it was prepared against; shows what it would do and changes nothing without --confirm.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[ABANDON_TICKET, ABANDON_CONFIRM],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "resume",
        summary: "Lift the pause that a refused login put on the agents of a harness, without signing in again.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[RESUME_HARNESS],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "factory",
        verb: "follow",
        summary: "Print the log of a factory run and follow it as it grows, with Claude's output rendered and every control character removed.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[WORKER],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "skills",
        verb: "list",
        summary: "List the published skills in the source directory and the files of each.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[SKILLS_SOURCE],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "skills",
        verb: "install",
        summary: "Copy the whole set of published skills into a harness's skills directory or any directory, replacing each skill that is missing or differs; shows the change and writes only with --confirm.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[
            SKILLS_SOURCE,
            SKILLS_DEST,
            SKILLS_TARGET,
            SKILLS_SCOPE,
            SKILLS_CONFIRM,
        ],
        kind: Kind::Read,
    },
    CommandSpec {
        resource: "skills",
        verb: "check",
        summary: "Compare the installed skills with the published ones, skill by skill; answers ok whatever it finds and says in current whether they are in line.",
        availability: Availability::Available("C5"),
        repo: Some(Refused),
        options: &[SKILLS_SOURCE, SKILLS_DEST, SKILLS_TARGET, SKILLS_SCOPE],
        kind: Kind::Read,
    },
];

pub fn find(resource: &str, verb: &str) -> Option<&'static CommandSpec> {
    COMMANDS
        .iter()
        .find(|command| command.resource == resource && command.verb == verb)
}

pub fn resource_commands(resource: &str) -> Vec<&'static CommandSpec> {
    COMMANDS
        .iter()
        .filter(|command| command.resource == resource)
        .collect()
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
