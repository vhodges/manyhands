use crate::factory::{MetadataPair, MetadataValue, TakeInput};

use super::take_text;

/// The text a request's intent digest is made from does not depend on the
/// build: serde_json keeps insertion order when a feature of another
/// dependency turns `preserve_order` on, so the keys are sorted. Conditions
/// are given here in an order that is neither the table's nor alphabetical.
#[test]
fn the_take_text_has_its_keys_in_one_order_whatever_the_build() {
    let take = [
        TakeInput {
            queue: Some(vec!["build".into()]),
            status: Some(vec!["open".into()]),
            project: Some(vec!["p".into()]),
            no_assignee: Some(true),
            metadata: Some(vec![MetadataPair {
                key: "wave".into(),
                value: MetadataValue::Text("07".into()),
            }]),
            ..TakeInput::default()
        },
        TakeInput {
            readiness: Some("ready".into()),
            priority: Some(vec![0, 1]),
            person_commented_since: Some(true),
            ..TakeInput::default()
        },
    ];
    assert_eq!(
        take_text(&take),
        concat!(
            r#"[{"metadata":[{"key":"wave","value":"07"}],"no_assignee":true,"#,
            r#""project":["p"],"queue":["build"],"status":["open"]},"#,
            r#"{"person_commented_since":true,"priority":[0,1],"readiness":"ready"}]"#
        )
    );
}
