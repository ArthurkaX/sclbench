use super::*;

fn connection_details_fields(details: &ConnectionDetails, side: SlotSide) -> Vec<DetailField> {
    let present = |v: String| match side {
        SlotSide::A => (Some(v), None),
        SlotSide::B => (None, Some(v)),
    };
    let (dev_a, dev_b) = present(details.device_index.to_string());
    let (net_a, net_b) = present(details.network_type.to_string());
    let (addr_a, addr_b) = present(details.plc_address.to_string());
    let (rack_a, rack_b) = present(details.rack.to_string());
    let (slot_a, slot_b) = present(details.slot.to_string());
    vec![
        changed_field("Device index", dev_a, dev_b),
        changed_field("Network type", net_a, net_b),
        changed_field("PLC address", addr_a, addr_b),
        changed_field("Rack", rack_a, rack_b),
        changed_field("Slot", slot_a, slot_b),
    ]
}

pub(crate) fn connections_section(diff: &ConnectionDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for change in &diff.differ_rows {
        let fields = change.fields.iter().map(pair_field).collect::<Vec<_>>();
        let subtitle = change
            .fields
            .iter()
            .map(|f| format!("{}: {} → {}", field_name(&f.name), f.a, f.b))
            .collect::<Vec<_>>()
            .join(" · ");
        rows.push(row(
            change.name.clone(),
            subtitle,
            Pill::Changed,
            fields,
            true,
            None,
        ));
    }
    for connection in &diff.only_a_rows {
        let mut fields = vec![changed_field("Name", Some(connection.name.clone()), None)];
        if let Some(details) = &connection.details {
            fields.extend(connection_details_fields(details, SlotSide::A));
        }
        rows.push(row(
            connection.name.clone(),
            format!(
                "only in A{}",
                match &connection.details {
                    Some(_) => " · parameters",
                    None => " · parameters absent",
                }
            ),
            Pill::OnlyA,
            fields,
            true,
            None,
        ));
    }
    for connection in &diff.only_b_rows {
        let mut fields = vec![changed_field("Name", None, Some(connection.name.clone()))];
        if let Some(details) = &connection.details {
            fields.extend(connection_details_fields(details, SlotSide::B));
        }
        rows.push(row(
            connection.name.clone(),
            format!(
                "only in B{}",
                match &connection.details {
                    Some(_) => " · parameters",
                    None => " · parameters absent",
                }
            ),
            Pill::OnlyB,
            fields,
            true,
            None,
        ));
    }
    rows
}
