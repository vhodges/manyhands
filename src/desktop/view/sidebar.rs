//! The constants other views share from the repository's detail that
//! Cycle 03a Part F took out of the item area: the Repositories panel
//! (`view::repositories`) and its menu now say what it said.

pub(crate) const RETRY: &str = "Retry";
/// The chosen repository's row says so in text: its mark's label.
pub(crate) const SELECTED: &str = "Selected";
/// The repository menu's Sharing…, while a share of the primary branch runs.
/// The words of Share and Update, naming the primary branch, are the model's
/// (`repo_sync_words`).
pub(crate) use crate::desktop::model::activity::copy::SHARING;
