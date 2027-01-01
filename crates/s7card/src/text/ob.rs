//! OB input sections: system inputs are not written into the source, user inputs are.

use roxmltree::Node;

const OB_SYSTEM_INPUTS: &[&str] = &[
    "Initial_Call",
    "Remanence",
    "Event_Count",
    "IO_State",
    "LADDR",
    "Channel",
    "MultiError",
    "BlockNr",
    "Reaction",
    "Fault_ID",
    "BlockType",
    "Area",
    "DBNr",
    "Csg_OBNr",
    "Csg_Prio",
    "Width",
];

pub(crate) fn is_system_input_section(members: &[Node<'_, '_>]) -> bool {
    !members.is_empty()
        && members.iter().all(|member| {
            member.attribute("Name").is_some_and(|name| {
                OB_SYSTEM_INPUTS
                    .iter()
                    .any(|known| name.eq_ignore_ascii_case(known))
            })
        })
}

#[cfg(test)]
mod tests {
    use crate::block::BlockKind;
    use crate::text::{BlockTextInput, render_block};
    use std::collections::BTreeMap;

    #[test]
    fn an_ob_input_section_with_a_user_input_is_kept() {
        let bi = br#"<BlockInterface><Part Kind="BlockSource">
          <Payload><Root /></Payload>
          <SubParts>
            <Part Kind="InputSection"><Payload><Root>
              <Member ID="1" Name="Initial_Call" Type="Bool" />
              <Member ID="2" Name="Extra" Type="Bool" />
            </Root></Payload></Part>
            <Part Kind="TempSection"><Payload><Root>
              <Member ID="3" Name="Tmp" Type="Int" />
            </Root></Payload></Part>
          </SubParts>
        </Part></BlockInterface>"#;
        let nw = br#"<Network Lang="STL" NetPos="1"><Statements /></Network>"#;
        let ob = BlockTextInput {
            kind: BlockKind::Ob,
            number: 1,
            name: "Main",
            title: None,
            comment: None,
            non_retain: false,
            ident_es: Some(b"<IdentES/>"),
            block_interface: Some(bi),
            line_comments: vec![],
            ident_container: None,
            networks: vec![(1, nw)],
            nw_titles: vec![],
            nw_comments: vec![],
        };
        let out = render_block(&ob, &BTreeMap::new()).unwrap();
        assert!(
            out.text
                .contains("VAR_INPUT\n  Initial_Call : Bool;\n  Extra : Bool;\nEND_VAR"),
            "{}",
            out.text
        );
        assert_eq!(out.unknowns, 0, "{}", out.text);
    }
}
