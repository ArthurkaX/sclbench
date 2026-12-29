//! What two panel backups both hold besides tags, alarms and text lists:
//! screens (paired by number, then name), limits and recipes.

use super::super::model::{Limit, Model, Recipe, Screen};
use super::common::FieldPair;
use super::matching::{differing_fields, match_items, optional};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ScreenRow {
    pub number: Option<u32>,
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub widgets: usize,
}

impl ScreenRow {
    pub(crate) fn who(&self) -> String {
        match self.number {
            Some(number) => format!("{number} {name}", name = self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenFieldDiff {
    pub number: Option<u32>,
    pub name: String,
    pub fields: Vec<FieldPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub differs: usize,
    pub only_a_rows: Vec<ScreenRow>,
    pub only_b_rows: Vec<ScreenRow>,
    pub differ_rows: Vec<ScreenFieldDiff>,
}

fn screen_keys(screen: &Screen) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(number) = screen.number {
        keys.push(format!("number:{number}"));
    }
    keys.push(format!("name:{}", screen.name));
    keys
}

fn screen_row(screen: &Screen) -> ScreenRow {
    ScreenRow {
        number: screen.number,
        name: screen.name.clone(),
        width: screen.width,
        height: screen.height,
        widgets: screen.widgets,
    }
}

pub(super) fn compare_screens(a: &Model, b: &Model) -> ScreenDiff {
    let matched = match_items(
        &a.screens,
        &b.screens,
        screen_keys,
        screen_keys,
        |sa, sb| {
            let number = |number: Option<u32>| {
                number.map_or_else(|| "none".to_owned(), |number| number.to_string())
            };
            let fields = differing_fields([
                ("number", number(sa.number), number(sb.number)),
                ("name", sa.name.clone(), sb.name.clone()),
                (
                    "size",
                    format!("{}x{}", sa.width, sa.height),
                    format!("{}x{}", sb.width, sb.height),
                ),
                ("widgets", sa.widgets.to_string(), sb.widgets.to_string()),
            ]);
            (!fields.is_empty()).then(|| ScreenFieldDiff {
                number: sa.number.or(sb.number),
                name: sa.name.clone(),
                fields,
            })
        },
        screen_row,
        screen_row,
    );
    ScreenDiff {
        in_both: matched.in_both,
        only_a: matched.only_a.len(),
        only_b: matched.only_b.len(),
        differs: matched.differs.len(),
        only_a_rows: matched.only_a,
        only_b_rows: matched.only_b,
        differ_rows: matched.differs,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LimitRow {
    pub name: Option<String>,
    pub tag: Option<String>,
    pub address: Option<String>,
    pub value_type: u32,
    pub min: u32,
    pub max: u32,
    pub range: String,
    pub auth_level: Option<u32>,
}

impl LimitRow {
    pub(crate) fn who(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| self.tag.clone().unwrap_or_else(|| "?".to_owned()))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LimitFieldDiff {
    pub name: Option<String>,
    pub fields: Vec<FieldPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LimitDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub differs: usize,
    pub only_a_rows: Vec<LimitRow>,
    pub only_b_rows: Vec<LimitRow>,
    pub differ_rows: Vec<LimitFieldDiff>,
}

fn limit_key(limit: &Limit) -> String {
    limit
        .name
        .clone()
        .unwrap_or_else(|| format!("#{}", limit.index))
}

fn limit_row(limit: &Limit) -> LimitRow {
    LimitRow {
        name: limit.name.clone(),
        tag: limit.tag.clone(),
        address: limit.address.clone(),
        value_type: limit.value_type,
        min: limit.min,
        max: limit.max,
        range: limit.range.clone(),
        auth_level: limit.auth_level,
    }
}

pub(super) fn compare_limits(a: &Model, b: &Model) -> LimitDiff {
    let matched = match_items(
        &a.limits,
        &b.limits,
        |limit| vec![limit_key(limit)],
        |limit| vec![limit_key(limit)],
        |la, lb| {
            let auth = |value: Option<u32>| {
                value.map_or_else(|| "none".to_owned(), |value| value.to_string())
            };
            let fields = differing_fields([
                ("tag", optional(&la.tag), optional(&lb.tag)),
                ("address", optional(&la.address), optional(&lb.address)),
                (
                    "value_type",
                    la.value_type.to_string(),
                    lb.value_type.to_string(),
                ),
                ("range", la.range.clone(), lb.range.clone()),
                ("auth_level", auth(la.auth_level), auth(lb.auth_level)),
            ]);
            (!fields.is_empty()).then(|| LimitFieldDiff {
                name: la.name.clone().or_else(|| lb.name.clone()),
                fields,
            })
        },
        limit_row,
        limit_row,
    );
    LimitDiff {
        in_both: matched.in_both,
        only_a: matched.only_a.len(),
        only_b: matched.only_b.len(),
        differs: matched.differs.len(),
        only_a_rows: matched.only_a,
        only_b_rows: matched.only_b,
        differ_rows: matched.differs,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeRow {
    pub element: String,
    pub tag: Option<String>,
    pub address: Option<String>,
    #[serde(rename = "type")]
    pub type_text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeFieldDiff {
    pub element: String,
    pub fields: Vec<FieldPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub differs: usize,
    pub only_a_rows: Vec<RecipeRow>,
    pub only_b_rows: Vec<RecipeRow>,
    pub differ_rows: Vec<RecipeFieldDiff>,
}

fn recipe_row(recipe: &Recipe) -> RecipeRow {
    RecipeRow {
        element: recipe.element.clone(),
        tag: recipe.tag.clone(),
        address: recipe.address.clone(),
        type_text: recipe.type_text.clone(),
    }
}

pub(super) fn compare_recipes(a: &Model, b: &Model) -> RecipeDiff {
    let matched = match_items(
        &a.recipes,
        &b.recipes,
        |recipe| vec![recipe.element.clone()],
        |recipe| vec![recipe.element.clone()],
        |ra, rb| {
            let fields = differing_fields([
                ("tag", optional(&ra.tag), optional(&rb.tag)),
                ("address", optional(&ra.address), optional(&rb.address)),
                ("type", optional(&ra.type_text), optional(&rb.type_text)),
            ]);
            (!fields.is_empty()).then(|| RecipeFieldDiff {
                element: ra.element.clone(),
                fields,
            })
        },
        recipe_row,
        recipe_row,
    );
    RecipeDiff {
        in_both: matched.in_both,
        only_a: matched.only_a.len(),
        only_b: matched.only_b.len(),
        differs: matched.differs.len(),
        only_a_rows: matched.only_a,
        only_b_rows: matched.only_b,
        differ_rows: matched.differs,
    }
}
