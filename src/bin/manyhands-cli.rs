// `ReadError` carries its whole scope by value, as the result contract has it.
#![allow(clippy::result_large_err)]

use std::ffi::OsString;

use manyhands::{
    repository::{ReadError, RepositoryService},
    results::ResultCode,
};
#[path = "manyhands-cli/admin.rs"]
mod admin;

#[path = "manyhands-cli/approve.rs"]
mod approve;
#[path = "manyhands-cli/authoring.rs"]
mod authoring;

#[path = "manyhands-cli/catalog.rs"]
mod catalog;
#[path = "manyhands-cli/collaboration.rs"]
mod collaboration;
#[path = "manyhands-cli/conflict.rs"]
mod conflict;
#[path = "manyhands-cli/discussion.rs"]
mod discussion;
#[path = "manyhands-cli/dispatch.rs"]
mod dispatch;
#[path = "manyhands-cli/dispatcher.rs"]
mod dispatcher;
#[path = "manyhands-cli/factory.rs"]
mod factory;
#[path = "manyhands-cli/fill.rs"]
mod fill;
#[path = "manyhands-cli/history.rs"]
mod history;
#[path = "manyhands-cli/human.rs"]
mod human;
#[path = "manyhands-cli/human_admin.rs"]
mod human_admin;
#[path = "manyhands-cli/human_authoring.rs"]
mod human_authoring;
#[path = "manyhands-cli/human_collaboration.rs"]
mod human_collaboration;
#[path = "manyhands-cli/human_lifecycle.rs"]
mod human_lifecycle;
#[path = "manyhands-cli/human_local_sync.rs"]
mod human_local_sync;
#[path = "manyhands-cli/input.rs"]
mod input;
#[path = "manyhands-cli/interrupt.rs"]
mod interrupt;
#[path = "manyhands-cli/lifecycle.rs"]
mod lifecycle;
#[path = "manyhands-cli/local_sync.rs"]
mod local_sync;
#[path = "manyhands-cli/mutate.rs"]
mod mutate;
#[path = "manyhands-cli/parse.rs"]
mod parse;
#[path = "manyhands-cli/polling.rs"]
mod polling;
#[path = "manyhands-cli/progress.rs"]
mod progress;
#[path = "manyhands-cli/prompt.rs"]
mod prompt;
#[path = "manyhands-cli/render.rs"]
mod render;
#[path = "manyhands-cli/retirement.rs"]
mod retirement;
#[path = "manyhands-cli/skills.rs"]
mod skills;
#[path = "manyhands-cli/startup.rs"]
mod startup;
#[path = "manyhands-cli/terminal.rs"]
mod terminal;

fn main() {
    let args: Vec<OsString> = std::env::args_os().collect();
    // The worker's side of a sandboxed run (design R-1, K-5): checked before
    // any other parsing, and in no help, catalog or inventory.
    if args.get(1).is_some_and(|first| first == "--factory-worker") {
        let status = manyhands::factory::run_stage(
            &args[2..],
            &mut std::io::stdin(),
            &mut std::io::stdout(),
        );
        std::process::exit(status);
    }
    let invocation = parse::parse(args);
    render::write_and_exit(startup::run(invocation, &mut RealStartup));
}

struct RealStartup;

impl startup::Startup for RealStartup {
    fn open_terminal(&mut self) -> Option<Box<dyn terminal::Terminal>> {
        terminal::open()
    }

    fn start_transport(&mut self) -> Result<(), ()> {
        // SAFETY: only argument parsing and controlling-terminal opening have run;
        // neither starts threads or native Git activity. Service opening follows.
        unsafe { manyhands::runtime::initialize_git_transport_before_threads() }.map_err(|_| ())
    }

    fn open_service(&mut self) -> Result<RepositoryService, ReadError> {
        let cwd = std::env::current_dir().map_err(|_| ReadError::new(ResultCode::InternalError))?;
        let factory = startup::factory_directory(std::env::var_os("MANYHANDS_FACTORY_DIR"), &cwd)?
            .or_else(manyhands::factory::default_factory_directory);
        manyhands::factory::start_factory_in(cwd.clone());
        match startup::data_directory(std::env::var_os("MANYHANDS_DATA_DIR"), &cwd)? {
            Some(path) => RepositoryService::open_at(&path),
            None => RepositoryService::open_default(),
        }
        .map(|service| service.with_factory_directory(factory))
        .map_err(ReadError::from)
    }
}
