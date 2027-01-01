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

/// True when a network element holds no child element and no non-whitespace text.
pub(crate) fn is_empty_network(root: Node<'_, '_>) -> bool {
    !root
        .children()
        .any(|child| child.is_element() || child.text().is_some_and(|text| !text.trim().is_empty()))
}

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

    #[test]
    fn empty_lad_and_fbd_networks_render_without_unrendered_marker() {
        let base = |kind: BlockKind, num: u32, name: &'static str, nw: &'static [u8]| {
            BlockTextInput {
            kind,
            number: num,
            name,
            title: None,
            comment: None,
            non_retain: false,
            ident_es: Some(b"<IdentES/>"),
            block_interface: Some(br#"<BlockInterface><Part Kind="BlockSource"><Payload><Root /></Payload></Part></BlockInterface>"#),
            line_comments: vec![],
            ident_container: None,
            networks: vec![(1, nw)],
            nw_titles: vec![(1, br#"<Dict><DictEntry>Empty net</DictEntry></Dict>"#)],
            nw_comments: vec![(1, br#"<Dict><DictEntry>Kept comment</DictEntry></Dict>"#)],
        }
        };
        let ob = render_block(
            &base(
                BlockKind::Ob,
                82,
                "Diag",
                br#"<Network Lang="LAD_CLASSIC" NetPos="1"></Network>"#,
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(ob.unknowns, 0, "{}", ob.text);
        assert!(ob.unrendered_networks.is_empty(), "{}", ob.text);
        assert!(!ob.scl);
        assert!(
            ob.text.contains(
                "BEGIN\nNETWORK\nTITLE = Empty net\n// Kept comment\nEND_ORGANIZATION_BLOCK"
            ),
            "{}",
            ob.text
        );

        let fbd = render_block(
            &base(
                BlockKind::Fb,
                10,
                "Blank",
                br#"<Network Lang="FBD_CLASSIC" NetPos="1">  </Network>"#,
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(fbd.unknowns, 0, "{}", fbd.text);
        assert!(fbd.unrendered_networks.is_empty(), "{}", fbd.text);

        let with_text = render_block(
            &base(
                BlockKind::Fc,
                11,
                "Texted",
                br#"<Network Lang="LAD_IEC" NetPos="1">data</Network>"#,
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(with_text.unrendered_networks.get("LAD_IEC"), Some(&1));

        let with_flgnet = render_block(
            &base(
                BlockKind::Fc,
                12,
                "Wired",
                br#"<Network Lang="FBD_IEC" NetPos="1"><FlgNet /></Network>"#,
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(with_flgnet.unrendered_networks.get("FBD_IEC"), Some(&1));

        let unknown_lang = render_block(
            &base(
                BlockKind::Fb,
                13,
                "Other",
                br#"<Network Lang="GRAPH" NetPos="1"></Network>"#,
            ),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(unknown_lang.unrendered_networks.get("GRAPH"), Some(&1));
    }

    #[test]
    fn marks_unrendered_lad_network_and_protected_block() {
        let fc = BlockTextInput {
            kind: BlockKind::Fc,
            number: 3,
            name: "Ladder",
            title: None,
            comment: None,
            non_retain: false,
            ident_es: None,
            block_interface: None,
            line_comments: vec![],
            ident_container: None,
            networks: vec![(
                0,
                br#"<Network Lang="LAD_CLASSIC" NetPos="3"><FlgNet /></Network>"#,
            )],
            nw_titles: vec![],
            nw_comments: vec![],
        };
        let out = render_block(&fc, &BTreeMap::new()).unwrap();
        assert_eq!(out.unrendered_networks.get("LAD_CLASSIC"), Some(&1));
        assert!(
            out.text
                .contains("// ?? network 3: LAD_CLASSIC not rendered")
        );

        let khp = BlockTextInput {
            kind: BlockKind::Fb,
            number: 4,
            name: "Secret",
            title: None,
            comment: None,
            non_retain: false,
            ident_es: Some(
                br#"<IdentES><KHP_BLOCK_MODEL_VERSION>2.0.0.6</KHP_BLOCK_MODEL_VERSION></IdentES>"#,
            ),
            block_interface: None,
            line_comments: vec![],
            ident_container: None,
            networks: vec![],
            nw_titles: vec![],
            nw_comments: vec![],
        };
        let pout = render_block(&khp, &BTreeMap::new()).unwrap();
        assert!(pout.protected);
        assert!(pout.text.contains("know-how protected"));
    }
}
