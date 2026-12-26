//! The columns of a table with no header the reader knows (none, or one in
//! another language), told from the cells: the address column reads as
//! addresses, a type column as data types, the name column holds one word
//! per row, the comment column several. When they cannot be told apart, the
//! `--sheet-cols` line to try, from what the cells looked like.

use super::{Columns, DATA_TYPES};
use crate::io::address;

/// How many rows, from the first that holds an address, are looked at.
const SAMPLE: usize = 200;

/// The share of a column's filled cells that must be of a kind for the
/// column to be that kind's: a header row the reader did not know, or a
/// spare row, does not turn it.
const MOST: f64 = 0.8;

/// The share of a comment column's filled cells that hold several words.
const WORDS: f64 = 0.5;

/// What the cells of one column are.
#[derive(Debug, Default, Clone)]
struct Column {
    filled: usize,
    addresses: usize,
    types: usize,
    /// A block (`FB 100`, `UDT 1`): a STEP 7 symbol table export lists the
    /// blocks' symbols beside the IO, the block in the address column and
    /// again in the type column. It counts for either kind, never alone.
    blocks: usize,
    /// One word, not a number.
    words: usize,
    /// Two words or more.
    phrases: usize,
    /// Distinct texts: a name column names each row apart, a unit column
    /// repeats itself.
    distinct: std::collections::BTreeSet<String>,
}

impl Column {
    fn share(&self, n: usize) -> f64 {
        match self.filled {
            0 => 0.0,
            filled => n as f64 / filled as f64,
        }
    }

    /// Reads as addresses: a block row does not turn it.
    fn is_address(&self) -> bool {
        self.addresses > 0 && self.share(self.addresses + self.blocks) >= MOST
    }

    /// Reads as data types: a block row does not turn it.
    fn is_type(&self) -> bool {
        self.types > 0 && self.share(self.types + self.blocks) >= MOST
    }
}

/// The columns, or why the cells do not tell them apart and the line to
/// try instead.
pub(super) fn columns(rows: &[(usize, Vec<String>)]) -> Result<Columns, String> {
    let stats = stats(rows);
    let addresses: Vec<usize> = (0..stats.len())
        .filter(|&n| stats[n].is_address())
        .collect();
    let address = match addresses.as_slice() {
        [one] => *one,
        [] => return Err(no_address(&stats)),
        many => {
            return Err(format!(
                "columns {} all read as addresses{}",
                list(many),
                try_line(&stats, many[0])
            ));
        }
    };
    let data_type = only(&stats, &[address], Column::is_type, |_| 0);
    let taken = [Some(address), data_type];
    let name = only(
        &stats,
        &taken.iter().flatten().copied().collect::<Vec<_>>(),
        |c| c.words > 0 && c.share(c.words) >= MOST,
        |c| c.distinct.len(),
    );
    let taken: Vec<usize> = [Some(address), data_type, name]
        .into_iter()
        .flatten()
        .collect();
    let comment = only(
        &stats,
        &taken,
        |c| c.phrases > 0 && c.share(c.phrases) >= WORDS,
        |c| c.phrases,
    );
    if name.is_none() && comment.is_none() {
        return Err(format!(
            "column {} reads as addresses, but no other column holds names (one word a row) or descriptions{}",
            address + 1,
            try_line(&stats, address)
        ));
    }
    Ok(Columns {
        address,
        name,
        comment,
        data_type,
    })
}

/// The one column not `taken` that `fits`, the one with the most `rank`
/// when several do; none when two rank the same.
fn only(
    stats: &[Column],
    taken: &[usize],
    fits: impl Fn(&Column) -> bool,
    rank: impl Fn(&Column) -> usize,
) -> Option<usize> {
    let mut fitting: Vec<(usize, usize)> = (0..stats.len())
        .filter(|n| !taken.contains(n) && fits(&stats[*n]))
        .map(|n| (rank(&stats[n]), n))
        .collect();
    fitting.sort_by_key(|f| std::cmp::Reverse(f.0));
    match fitting.as_slice() {
        [] => None,
        [(_, n)] => Some(*n),
        [(first, n), (second, _), ..] => (first > second).then_some(*n),
    }
}

/// The cells of the rows from the first one holding an address.
fn stats(rows: &[(usize, Vec<String>)]) -> Vec<Column> {
    let first = rows
        .iter()
        .position(|(_, row)| row.iter().any(|c| address::parse(c).is_ok()))
        .unwrap_or(0);
    let width = rows.iter().map(|(_, row)| row.len()).max().unwrap_or(0);
    let mut stats = vec![Column::default(); width];
    for (_, row) in rows[first..].iter().take(SAMPLE) {
        for (cell, column) in row.iter().zip(stats.iter_mut()) {
            let cell = cell.trim();
            if cell.is_empty() {
                continue;
            }
            column.filled += 1;
            column.distinct.insert(cell.to_owned());
            match address::parse(cell) {
                Ok(_) => column.addresses += 1,
                Err(address::Refusal::Block) => column.blocks += 1,
                Err(_) if is_type(cell) => column.types += 1,
                Err(_) if cell.split_whitespace().nth(1).is_some() => column.phrases += 1,
                Err(_) if cell.parse::<f64>().is_err() => column.words += 1,
                Err(_) => {}
            }
        }
    }
    stats
}

/// A data type a type column may give, or a width (`bit`).
fn is_type(cell: &str) -> bool {
    let upper = cell.to_ascii_uppercase();
    upper == "BIT" || DATA_TYPES.contains(&upper.as_str())
}

/// Why no column is the address column, with the line to try.
fn no_address(stats: &[Column]) -> String {
    let best = (0..stats.len()).max_by_key(|&n| stats[n].addresses);
    match best.filter(|&n| stats[n].addresses > 0) {
        Some(n) => format!(
            "no column reads as addresses in most rows (column {} in {} of {}){}",
            n + 1,
            stats[n].addresses,
            stats[n].filled,
            try_line(stats, n)
        ),
        None => "no column reads as addresses (I 0.0, %IW64, PQW 256, E 1.7): name the columns with --sheet-cols address=N,name=N,comment=N,type=N (counted from 1)".into(),
    }
}

/// `: try --sheet-cols address=2,name=1,comment=4,type=3`, the address
/// column given and the others guessed from the cells looser than
/// [`columns`] takes them: the user checks one line instead of counting.
fn try_line(stats: &[Column], address: usize) -> String {
    let others: Vec<usize> = (0..stats.len()).filter(|&n| n != address).collect();
    let most = |of: &dyn Fn(&Column) -> usize, taken: &[usize]| {
        others
            .iter()
            .copied()
            .filter(|n| !taken.contains(n) && of(&stats[*n]) > 0)
            .max_by_key(|&n| (of(&stats[n]), std::cmp::Reverse(n)))
    };
    let data_type = most(&|c| c.types, &[]);
    let name = most(&|c| c.words, &data_type.into_iter().collect::<Vec<_>>());
    let taken: Vec<usize> = [data_type, name].into_iter().flatten().collect();
    let comment = most(&|c| c.phrases, &taken);
    let columns = Columns {
        address,
        // a spec needs a name or a comment: the next column when the
        // cells suggest neither
        name: name.or_else(|| {
            comment
                .is_none()
                .then_some(others.first().copied())
                .flatten()
        }),
        comment,
        data_type,
    };
    format!(
        ": try --sheet-cols {} (columns counted from 1)",
        columns.spec()
    )
}

/// `2, 3 and 5`, counted from 1.
fn list(columns: &[usize]) -> String {
    let names: Vec<String> = columns.iter().map(|n| (n + 1).to_string()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.join(""),
    }
}
