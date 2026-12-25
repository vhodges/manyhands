use std::ffi::OsString;

use clap::{Arg, ArgAction, ArgMatches, Command};

use manyhands::canonical::metadata::{MetadataKind, is_never_unknown};
use manyhands::repository::MetadataMatch;

use super::catalog::{self, Availability, CommandSpec, Kind};

/// Reads one `--metadata` text: the key is what comes before the first `=`,
/// the value what follows it, and no `=` asks for presence.
pub fn metadata_match(text: &str) -> MetadataMatch {
    match text.split_once('=') {
        Some((key, value)) => MetadataMatch {
            key: key.to_owned(),
            value: Some(value.to_owned()),
        },
        None => MetadataMatch {
            key: text.to_owned(),
            value: None,
        },
    }
}

#[derive(Debug)]
pub struct Invocation {
    pub json: bool,
    pub action: Action,
}

#[derive(Debug)]
pub enum HelpTarget {
    Root,
    Resource(&'static str),
    Command(&'static CommandSpec),
}

#[derive(Debug)]
pub enum Action {
    Help(HelpTarget),
    Version,
    Usage {
        command: Option<&'static CommandSpec>,
        detail: String,
    },
    Unavailable {
        command: &'static CommandSpec,
    },
    Run {
        command: &'static CommandSpec,
        args: clap::ArgMatches,
    },
}

/// Build the shared parser/help tree from the catalog.
pub fn command() -> Command {
    let mut root = base_command("manyhands-cli")
        .bin_name("manyhands-cli")
        .args_override_self(true)
        .subcommand_required(false);
    for (name, summary) in [
        ("json", "Write a JSON result."),
        ("non-interactive", "Run without terminal prompts."),
        ("help", "Show help."),
        ("version", "Show the version."),
    ] {
        root = root.arg(
            Arg::new(name)
                .long(name)
                .action(ArgAction::SetTrue)
                .global(true)
                .help(summary),
        );
    }
    let mut resources = Vec::new();
    for spec in catalog::COMMANDS {
        if resources.contains(&spec.resource) {
            continue;
        }
        resources.push(spec.resource);
        let mut resource = base_command(spec.resource).subcommand_required(false);
        for spec in catalog::resource_commands(spec.resource) {
            resource = resource.subcommand(verb_command(spec));
        }
        root = root.subcommand(resource);
    }
    root
}

fn verb_command(spec: &CommandSpec) -> Command {
    let mut verb = base_command(spec.verb).about(spec.summary);
    match spec.availability {
        Availability::Available(_) => {
            for option in spec.options {
                let name = option.name.strip_prefix("--").expect("catalog long option");
                let mut arg = Arg::new(name).long(name).help(option.summary);
                if let Some(value) = option.value {
                    // `Append` does not take the root's `args_override_self`.
                    let action = if option.repeatable {
                        ArgAction::Append
                    } else {
                        ArgAction::Set
                    };
                    arg = arg.value_name(value).action(action);
                } else {
                    arg = arg.action(ArgAction::SetTrue);
                }
                arg = match name {
                    "kind" => arg.value_parser(["ticket", "document"]),
                    "closure" => arg
                        .value_parser(["open", "closed", "closing", "all"])
                        .default_value("all"),
                    "order" => arg
                        .value_parser(["changed", "priority"])
                        .default_value("changed"),
                    "direction" => arg
                        .value_parser(["down", "up", "both"])
                        .default_value("down"),
                    "as" => arg.value_parser(["publish", "release"]),
                    "target" => arg.value_parser(["claude", "agents"]),
                    "scope" => arg.value_parser(["project", "user"]),
                    "depth" => arg.value_parser(clap::value_parser!(u32)),
                    _ => arg,
                };
                // Required inputs are validated only after help/version.
                verb = verb.arg(arg);
            }
        }
        Availability::Planned(_) => {
            verb = verb.arg(
                Arg::new("rest")
                    .num_args(0..)
                    .trailing_var_arg(true)
                    .allow_hyphen_values(true),
            );
        }
    }
    verb
}

fn base_command(name: &'static str) -> Command {
    Command::new(name)
        .disable_help_flag(true)
        .disable_help_subcommand(true)
        .disable_version_flag(true)
}

pub fn parse(args: Vec<OsString>) -> Invocation {
    let raw_json = json_requested(&args);
    let raw_help = help_requested(&args);
    let matches = match command().try_get_matches_from(&args) {
        Ok(matches) => matches,
        Err(error) => {
            let target = raw_target(&args);
            let detail = if matches!(&target,HelpTarget::Command(spec) if spec.delivered_by()!="C1")
            {
                "Invalid command options. Use --help for accepted options.".to_owned()
            } else {
                error.render().to_string()
            };
            let action = if raw_help {
                Action::Help(target)
            } else {
                Action::Usage {
                    command: match target {
                        HelpTarget::Command(command) => Some(command),
                        _ => None,
                    },
                    detail,
                }
            };
            return Invocation {
                json: raw_json,
                action,
            };
        }
    };
    let json = matches.get_flag("json") || raw_json;
    let resource = matches.subcommand();
    let selected = resource.and_then(|(resource, matches)| {
        matches.subcommand().map(|(verb, args)| {
            (
                catalog::find(resource, verb).expect("command built from catalog"),
                args,
            )
        })
    });
    let action = if matches.get_flag("help") || raw_help {
        Action::Help(match selected {
            Some((command, _)) => HelpTarget::Command(command),
            None => match resource {
                Some((resource, _)) => {
                    HelpTarget::Resource(catalog::resource_commands(resource)[0].resource)
                }
                None => HelpTarget::Root,
            },
        })
    } else if matches.get_flag("version") {
        Action::Version
    } else if let Some((resource, _)) = resource {
        if let Some((command, args)) = selected {
            match command.availability {
                Availability::Planned(_) => Action::Unavailable { command },
                Availability::Available(_) => match validate(command, args) {
                    Ok(()) => Action::Run {
                        command,
                        args: args.clone(),
                    },
                    Err(detail) => Action::Usage {
                        command: Some(command),
                        detail,
                    },
                },
            }
        } else {
            Action::Help(HelpTarget::Resource(
                catalog::resource_commands(resource)[0].resource,
            ))
        }
    } else {
        Action::Help(HelpTarget::Root)
    };
    Invocation { json, action }
}

fn validate(command: &CommandSpec, args: &ArgMatches) -> Result<(), String> {
    for option in command.options.iter().filter(|option| option.required) {
        let name = option.name.strip_prefix("--").expect("catalog long option");
        if !args.contains_id(name) {
            return Err(format!("{} is required.", option.name));
        }
    }
    match (command.resource, command.verb) {
        ("document" | "ticket", "show") => {
            let id = args.contains_id("id");
            let path = args.contains_id("path");
            if id == path {
                return Err("Exactly one of --id or --path is required.".to_owned());
            }
            if args.contains_id("context") && !path {
                return Err("--context requires --path.".to_owned());
            }
        }
        ("ticket", "check") if !args.contains_id("deps") && !args.contains_id("parent") => {
            return Err("ticket check needs --deps or --parent.".to_owned());
        }
        ("ticket" | "document", "list" | "ready" | "blocked" | "plan") => {
            let kind = if command.resource == "ticket" {
                MetadataKind::Ticket
            } else {
                MetadataKind::Document
            };
            for text in args
                .try_get_many::<String>("metadata")
                .ok()
                .flatten()
                .into_iter()
                .flatten()
            {
                let wanted = metadata_match(text);
                if wanted.key.is_empty() {
                    return Err("--metadata needs a key.".to_owned());
                }
                if is_never_unknown(kind, &wanted.key) {
                    return Err(format!(
                        "--metadata {:?} names a key a {} never holds as metadata.",
                        wanted.key, command.resource
                    ));
                }
            }
            if command.resource == "ticket" {
                ticket_field_filters(args)?;
            }
            if (command.resource, command.verb) == ("ticket", "list")
                && args.get_flag("ready")
                && args.get_flag("blocked")
            {
                return Err("--ready conflicts with --blocked.".to_owned());
            }
        }
        ("host", "inspect" | "observe") => {
            if let Some(text) = args.get_one::<String>("authority") {
                authority(text)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The rules of the field filters of a ticket verb that has them.
fn ticket_field_filters(args: &ArgMatches) -> Result<(), String> {
    let given = |name: &str| {
        args.try_get_many::<String>(name)
            .is_ok_and(|values| values.is_some())
    };
    let set = |name: &str| args.try_get_one::<bool>(name).ok().flatten().copied() == Some(true);
    for text in args
        .try_get_many::<String>("priority")
        .ok()
        .flatten()
        .into_iter()
        .flatten()
    {
        if priority_text(text).is_none() {
            return Err(
                "--priority needs a whole number from 0 to 2147483647, written in digits."
                    .to_owned(),
            );
        }
    }
    if given("queue") && set("no-queue") {
        return Err("--queue conflicts with --no-queue.".to_owned());
    }
    if given("assignee") && set("no-assignee") {
        return Err("--assignee conflicts with --no-assignee.".to_owned());
    }
    Ok(())
}

/// A priority as typed: one to ten ASCII digits, at most `PRIORITY_MAX`. The
/// text is checked, not parsed by `u32::from_str`, which takes a leading `+`.
pub fn priority_text(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 10 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>()
        .ok()
        .filter(|priority| *priority <= manyhands::canonical::PRIORITY_MAX)
}

/// Rules checked by startup after the mode is known. Errors hold usage detail
/// for human stderr.
pub fn mode_rules(spec: &CommandSpec, args: &ArgMatches, interactive: bool) -> Result<(), String> {
    if !matches!(spec.kind, Kind::Mutation { .. }) {
        return Ok(());
    }
    let prepare = args.get_flag("prepare");
    let request_id = args.contains_id("request-id");
    if prepare && request_id {
        return Err("--prepare conflicts with --request-id.".to_owned());
    }
    if prepare && args.contains_id("confirm") {
        return Err("--prepare conflicts with --confirm.".to_owned());
    }
    if !interactive && !prepare && !request_id {
        return Err("--request-id is required for a non-interactive mutation.".to_owned());
    }
    Ok(())
}

fn raw_target(args: &[OsString]) -> HelpTarget {
    let mut words = args
        .iter()
        .skip(1)
        .take_while(|arg| *arg != "--")
        .filter(|arg| !arg.as_encoded_bytes().starts_with(b"-"));
    let Some(resource) = words.next().and_then(|word| word.to_str()) else {
        return HelpTarget::Root;
    };
    if let Some(command) = words
        .next()
        .and_then(|word| word.to_str())
        .and_then(|verb| catalog::find(resource, verb))
    {
        return HelpTarget::Command(command);
    }
    match catalog::resource_commands(resource).first() {
        Some(command) => HelpTarget::Resource(command.resource),
        None => HelpTarget::Root,
    }
}

pub fn json_requested(args: &[OsString]) -> bool {
    flag_requested(args, "--json")
}

pub fn help_requested(args: &[OsString]) -> bool {
    flag_requested(args, "--help")
}

fn flag_requested(args: &[OsString], flag: &str) -> bool {
    args.iter()
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == flag)
}

pub fn authority(text: &str) -> Result<(String, u16), String> {
    let invalid = || {
        "--authority must be host[:port] or [IPv6][:port], with a port from 1 to 65535.".to_owned()
    };
    let (host, port) = if let Some(bracketed) = text.strip_prefix('[') {
        let (host, suffix) = bracketed.split_once(']').ok_or_else(invalid)?;
        host.parse::<std::net::Ipv6Addr>().map_err(|_| invalid())?;
        let port = if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':').ok_or_else(invalid)?)
        };
        (host, port)
    } else {
        let (host, port) = match text.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (text, None),
        };
        if host.is_empty()
            || host.contains(['[', ']', '@', '/'])
            || host.chars().any(char::is_whitespace)
        {
            return Err(invalid());
        }
        (host, port)
    };
    let port = match port {
        Some(text) => {
            if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(invalid());
            }
            let port = text.parse::<u16>().map_err(|_| invalid())?;
            if port == 0 {
                return Err(invalid());
            }
            port
        }
        None => 22,
    };
    Ok((host.to_owned(), port))
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
