//! A ticket's relationships (design, Item Inspection, Relationships),
//! drawn in its details sheet (R-54): four groups, Dependencies,
//! Dependents, Parent and Children, then the ticket's relationship
//! problems. The sheet places each group in its own row, under its label
//! (Waiting on, Dependents, Parent, Children), so a group names itself to
//! assistive tech only.
//!
//! Each row gives the related ticket's short code and title, as the
//! library returned them, its lifecycle and its resolution, each in text,
//! and its ID. A row with a resolved target is a tab stop, so Tab within
//! the sheet reaches it; a click, Enter or Space on it opens the ticket by
//! its ID in the tab's repository, which closes the sheet. An unresolved
//! target shows the ID it names and says, in fixed text, that it cannot be
//! opened; it offers no action and no focus. A document, and a
//! nonconforming entry, have no relationships.

use std::collections::{HashMap, HashSet};

use gpui_kit::{
    AnyElement, ClickEvent, Context, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Role, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    component::{ActiveTheme, h_flex, v_flex},
    div,
};
use manyhands::repository::ProblemDto;

use super::{
    item::{ItemPane, text},
    tickets::lifecycle_label,
};
use crate::desktop::model::{
    list_state::ListState,
    navigation::OpenTarget,
    relationships::{
        CANNOT_OPEN, CHILDREN, DEPENDENCIES, DEPENDENTS, NAMES_UNAVAILABLE, NONE, PARENT,
        PROBLEMS, RelatedRow, resolution_label,
    },
};

/// A relationship row's focus key: its group's row name, its ticket's ID
/// and which row of that ID in the group it is.
pub(crate) type RowKey = (&'static str, String, usize);

/// A row of the relationships was activated, or the details sheet's
/// Inspect link: open its target, a ticket by ID or the item's file by its
/// path, in a tab.
pub(crate) struct OpenRelated(pub OpenTarget);

/// The relationships, each part for its row of the ticket's details
/// sheet.
pub(in crate::desktop::view) struct Groups {
    pub dependencies: AnyElement,
    pub dependents: AnyElement,
    pub parent: AnyElement,
    pub children: AnyElement,
    /// The ticket's problems with its `deps` and `parent`, when it has any.
    pub problems: Option<AnyElement>,
}

impl EventEmitter<OpenRelated> for ItemPane {}

/// How one group's elements are named: the group by `group`, its rows by
/// `(row, ix)`, and each row's cells by `rel-{cell}-{ix}-{name}`.
struct Group {
    group: &'static str,
    name: &'static str,
    row: &'static str,
    cell: &'static str,
}

const DEPENDENCY_GROUP: Group = Group {
    group: "rel-dependencies",
    name: DEPENDENCIES,
    row: "rel-dependency",
    cell: "dependency",
};
const DEPENDENT_GROUP: Group = Group {
    group: "rel-dependents",
    name: DEPENDENTS,
    row: "rel-dependent",
    cell: "dependent",
};
const PARENT_GROUP: Group = Group {
    group: "rel-parent-group",
    name: PARENT,
    row: "rel-parent",
    cell: "parent",
};
const CHILD_GROUP: Group = Group {
    group: "rel-children",
    name: CHILDREN,
    row: "rel-child",
    cell: "child",
};

/// A row's text for assistive technology: what it shows, in order.
fn summary(row: &RelatedRow) -> String {
    row.name()
        .parts()
        .map(str::to_owned)
        .chain(
            [
                row.lifecycle
                    .map(|lifecycle| lifecycle_label(lifecycle).to_owned()),
                Some(resolution_label(row.resolved).to_owned()),
                Some(row.id.clone()),
            ]
            .into_iter()
            .flatten(),
        )
        .collect::<Vec<_>>()
        .join(", ")
}

impl ItemPane {
    /// The groups, for a ticket whose item read has landed; `None` for a
    /// document or a nonconforming entry. The focus of a row not drawn
    /// in this frame is dropped.
    pub(super) fn relationship_groups(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Groups> {
        let relationships = self.model.relationships()?;
        let dependency_rows = relationships.dependency_rows();
        let dependent_rows = relationships.dependent_rows();
        let parent_rows: Vec<RelatedRow> = relationships.parent_row().into_iter().collect();
        let child_rows = relationships.child_rows();
        let problems = relationships.problems().to_vec();
        // A group read by its own read says how that read stands, and
        // says None only once it has landed.
        let dependents_known = relationships.dependents().rows().is_some();
        let children_known = relationships.children().rows().is_some();
        let dependents_status = self
            .status("dependents", relationships.dependents(), cx)
            .into_any_element();
        let children_status = self
            .status("children", relationships.children(), cx)
            .into_any_element();
        let mut drawn = HashSet::new();
        // The dependents read also names the dependencies: without it
        // their rows show IDs alone, and the group says why.
        let names_missing = !dependency_rows.is_empty()
            && matches!(
                relationships.dependents(),
                ListState::Busy | ListState::Failed(_)
            );
        let names_status = names_missing.then(|| {
            text("dependencies-names-unavailable", NAMES_UNAVAILABLE)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .into_any_element()
        });
        let dependencies = self.group(
            &DEPENDENCY_GROUP,
            names_status,
            &dependency_rows,
            true,
            &mut drawn,
            window,
            cx,
        );
        let dependents = self.group(
            &DEPENDENT_GROUP,
            Some(dependents_status),
            &dependent_rows,
            dependents_known,
            &mut drawn,
            window,
            cx,
        );
        let parent = self.group(
            &PARENT_GROUP,
            None,
            &parent_rows,
            true,
            &mut drawn,
            window,
            cx,
        );
        let children = self.group(
            &CHILD_GROUP,
            Some(children_status),
            &child_rows,
            children_known,
            &mut drawn,
            window,
            cx,
        );
        self.row_focus.retain(|key, _| drawn.contains(key));
        Some(Groups {
            dependencies: dependencies.into_any_element(),
            dependents: dependents.into_any_element(),
            parent: parent.into_any_element(),
            children: children.into_any_element(),
            problems: self
                .relationship_problems(&problems, cx)
                .map(IntoElement::into_any_element),
        })
    }

    /// One group, named for assistive tech: the state of its read when it
    /// has one, then its rows, or None once it is known to have none. Each
    /// row that can be opened is keyed by its ticket's ID and which row of
    /// that ID in the group it is, and recorded in `drawn`.
    #[allow(clippy::too_many_arguments)]
    fn group(
        &mut self,
        group: &Group,
        status: Option<AnyElement>,
        rows: &[RelatedRow],
        known: bool,
        drawn: &mut HashSet<RowKey>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let empty = (known && rows.is_empty()).then(|| {
            text(format!("rel-{}-none", group.cell), NONE)
                .text_xs()
                .text_color(muted)
        });
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let rows: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(ix, row)| {
                let nth = seen.entry(row.id.as_str()).or_default();
                let key = (group.row, row.id.clone(), *nth);
                *nth += 1;
                self.related_row(group, ix, key, row, drawn, window, cx)
            })
            .collect();
        v_flex()
            .id(group.group)
            .test_support()
            .aria_label(group.name)
            .gap_1()
            .children(status)
            .children(rows)
            .children(empty)
    }

    /// One related ticket, drawn at `ix`. A resolved one is a tab stop,
    /// its focus kept under `key`, revealed in the sheet's scroll, and opens
    /// its ticket when activated; the focused one is outlined.
    #[allow(clippy::too_many_arguments)]
    fn related_row(
        &mut self,
        group: &Group,
        ix: usize,
        key: RowKey,
        row: &RelatedRow,
        drawn: &mut HashSet<RowKey>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (muted, border, ring) = (theme.muted_foreground, theme.border, theme.ring);
        let cell = |name: &str| format!("rel-{}-{ix}-{name}", group.cell);
        let mut element = h_flex()
            .id((group.row, ix))
            .test_support()
            .aria_label(summary(row))
            .flex_wrap()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(border)
            .children(
                row.name()
                    .slug
                    .map(|slug| text(cell("slug"), slug).text_sm()),
            )
            .children(
                row.name()
                    .title
                    .map(|title| text(cell("title"), title).text_sm()),
            )
            .children(row.lifecycle.map(|lifecycle| {
                text(cell("lifecycle"), lifecycle_label(lifecycle))
                    .text_xs()
                    .text_color(muted)
            }))
            .child(
                text(cell("resolution"), resolution_label(row.resolved))
                    .text_xs()
                    .text_color(muted),
            )
            .child(text(cell("id"), row.id.clone()).text_xs().text_color(muted));
        match row.target(&self.repo().to_owned()) {
            Some(target) => {
                drawn.insert(key.clone());
                let focus = self
                    .row_focus
                    .entry(key)
                    // A handle of its own is a tab stop only when it says so.
                    .or_insert_with(|| cx.focus_handle().tab_stop(true))
                    .clone();
                if focus.is_focused(window) {
                    element = element.border_2().border_color(ring);
                }
                element
                    .relative()
                    .child(self.sheet_scroll.marker(&focus))
                    .role(Role::Button)
                    .track_focus(&focus)
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(OpenRelated(target.clone()))
                    }))
                    .into_any_element()
            }
            None => element
                .child(
                    text(cell("cannot-open"), CANNOT_OPEN)
                        .text_xs()
                        .text_color(muted),
                )
                .into_any_element(),
        }
    }

    /// The ticket's problems with its `deps` and `parent`, each with its
    /// guidance, the ID it is about and its path.
    fn relationship_problems(
        &self,
        problems: &[ProblemDto],
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if problems.is_empty() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        Some(
            v_flex()
                .id("rel-problems")
                .test_support()
                .aria_label(PROBLEMS)
                .gap_1()
                .child(div().text_xs().text_color(muted).child(PROBLEMS))
                .children(problems.iter().enumerate().map(|(ix, problem)| {
                    v_flex()
                        .child(text(("rel-problem", ix), problem.code.as_str()).text_sm())
                        .child(
                            text(("rel-problem-guidance", ix), problem.guidance())
                                .text_xs()
                                .text_color(muted),
                        )
                        .children(problem.target_id.clone().map(|id| {
                            text(("rel-problem-target", ix), id)
                                .text_xs()
                                .text_color(muted)
                        }))
                        .children(problem.path.clone().map(|path| {
                            text(("rel-problem-path", ix), path)
                                .text_xs()
                                .text_color(muted)
                        }))
                })),
        )
    }
}

#[cfg(all(test, feature = "desktop-test-support"))]
#[path = "relationships_tests.rs"]
mod tests;
