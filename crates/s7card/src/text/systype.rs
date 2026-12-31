//! Public layouts of S7-1500 system data types that a block's own
//! documents do not carry. Every entry names its evidence; types without
//! evidence stay unresolved (`??ID`) in the rendered text.

pub(crate) fn builtin_rid(rid: &str) -> Option<&'static str> {
    match rid {
        "0x02000000" => Some("Void"),
        "0x02000001" => Some("Bool"),
        "0x02000002" => Some("Byte"),
        "0x02000004" => Some("Word"),
        "0x02000005" => Some("Int"),
        "0x02000006" => Some("DWord"),
        "0x02000007" => Some("DInt"),
        "0x02000008" => Some("Real"),
        "0x0200000B" => Some("Time"),
        "0x0200000C" => Some("S5Time"),
        "0x0200000E" => Some("Date_And_Time"),
        "0x02000013" => Some("String"),
        "0x02000016" => Some("Any"),
        "0x0200001D" => Some("Timer"),
        "0x0200001F" => Some("TON_TIME"),
        "0x02000030" => Some("LReal"),
        "0x02000034" => Some("USInt"),
        "0x02000035" => Some("UInt"),
        "0x02000036" => Some("UDInt"),
        "0x0200003C" => Some("ARef"),
        "0x02000043" => Some("DTL"),
        "0x02000060" => Some("Remote"),
        "0x02000091" => Some("HW_IOSYSTEM"),
        "0x020000D0" => Some("DB_ANY"),
        "0x0200020B" => Some("TCON_IP_v4"),
        "0x02000235" => Some("TDiag_Status"),
        _ => None,
    }
}

pub(crate) enum SysKind {
    Scalar,
    Array { lower: i64, upper: i64 },
    Struct(&'static [SysField]),
}

pub(crate) struct SysField {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) kind: SysKind,
}

// DTL: Siemens S7-1500 system data type "DTL" (Date and Time Long),
// fields in order (YEAR, MONTH, DAY, WEEKDAY, HOUR, MINUTE, SECOND,
// NANOSECOND); field names and order: a DB exported by TIA with a DTL member.
static DTL_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "YEAR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "MONTH",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "DAY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "WEEKDAY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "HOUR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "MINUTE",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "57",
        name: "SECOND",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "58",
        name: "NANOSECOND",
        kind: SysKind::Scalar,
    },
];

// TCON_IP_v4: Siemens S7-1500 system data type "TCON_IP_v4" (TCP/IP
// connection description); fields and nested RemoteAddress.ADDR:
// a DB and an FB exported by TIA with a TCON_IP_v4 member.
static TCON_IP_V4_REMOTE_ADDRESS: &[SysField] = &[SysField {
    id: "51",
    name: "ADDR",
    kind: SysKind::Array { lower: 1, upper: 4 },
}];
static TCON_IP_V4_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "InterfaceId",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "ConnectionType",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "ActiveEstablished",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "RemoteAddress",
        kind: SysKind::Struct(TCON_IP_V4_REMOTE_ADDRESS),
    },
    SysField {
        id: "56",
        name: "RemotePort",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "57",
        name: "LocalPort",
        kind: SysKind::Scalar,
    },
];

// IEC_TIMER / TON_TIME: Siemens S7-1500 IEC timer system data types
// (IEC_TIMER, TON_TIME, TOF_TIME, TP_TIME); fields ST, PT, RU, IN:
// a DB exported by TIA with timer members.
static TIMER_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "ST",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "PT",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "RU",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "IN",
        kind: SysKind::Scalar,
    },
];

// GET: Siemens S7-1500 GET instruction (SFB) interface: Input REQ, ID;
// Output NDR, ERROR, STATUS; InOut ADDR_1..4, RD_1..4.
// Evidence: a call in a block exported by TIA and the GET
// instruction parameter list in the S7-1500 System Manual.
static GET_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "REQ",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "NDR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "ADDR_1",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "57",
        name: "ADDR_2",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "58",
        name: "ADDR_3",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "59",
        name: "ADDR_4",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "60",
        name: "RD_1",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "61",
        name: "RD_2",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "62",
        name: "RD_3",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "63",
        name: "RD_4",
        kind: SysKind::Scalar,
    },
];

// PUT: Siemens S7-1500 PUT instruction (SFB) interface: Input REQ, ID;
// Output DONE, ERROR, STATUS; InOut ADDR_1..4, SD_1..4.
// Evidence: a call in a block exported by TIA and the PUT
// instruction parameter list in the S7-1500 System Manual.
static PUT_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "REQ",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "DONE",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "ADDR_1",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "57",
        name: "ADDR_2",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "58",
        name: "ADDR_3",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "59",
        name: "ADDR_4",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "60",
        name: "SD_1",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "61",
        name: "SD_2",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "62",
        name: "SD_3",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "63",
        name: "SD_4",
        kind: SysKind::Scalar,
    },
];

// MB_CLIENT helper types: Siemens S7-1500 MB_CLIENT instruction internal
// interface data types; fields named in
// an instance DB exported by TIA.
static TCON_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "REQ",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "DONE",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "BUSY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
];
static TDISCON_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "REQ",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "DONE",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "BUSY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
];
static TSEND_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "REQ",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "LEN",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "DONE",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "BUSY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "57",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
];
static TRCV_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "EN_R",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "LEN",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "ADHOC",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "NDR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "BUSY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "57",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "58",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "59",
        name: "RCVD_LEN",
        kind: SysKind::Scalar,
    },
];
static TRESET_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "REQ",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "DONE",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "BUSY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
];
static TDIAG_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "REQ",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "DONE",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "BUSY",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "ERROR",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "STATUS",
        kind: SysKind::Scalar,
    },
];
static TDIAG_STATUS_FIELDS: &[SysField] = &[
    SysField {
        id: "51",
        name: "InterfaceId",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "52",
        name: "ID",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "53",
        name: "ConnectionType",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "54",
        name: "ActiveEstablished",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "55",
        name: "State",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "56",
        name: "Kind",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "57",
        name: "SentBytes",
        kind: SysKind::Scalar,
    },
    SysField {
        id: "58",
        name: "ReceivedBytes",
        kind: SysKind::Scalar,
    },
];

pub(crate) fn system_fields(name: &str) -> Option<&'static [SysField]> {
    match name {
        "DTL" => Some(DTL_FIELDS),
        "TCON_IP_v4" => Some(TCON_IP_V4_FIELDS),
        "IEC_TIMER" | "TON_TIME" | "TOF_TIME" | "TP_TIME" => Some(TIMER_FIELDS),
        "GET" => Some(GET_FIELDS),
        "PUT" => Some(PUT_FIELDS),
        "TCON" => Some(TCON_FIELDS),
        "TDISCON" => Some(TDISCON_FIELDS),
        "TSEND" => Some(TSEND_FIELDS),
        "TRCV" => Some(TRCV_FIELDS),
        "T_RESET" => Some(TRESET_FIELDS),
        "T_DIAG" => Some(TDIAG_FIELDS),
        "TDiag_Status" => Some(TDIAG_STATUS_FIELDS),
        _ => None,
    }
}
