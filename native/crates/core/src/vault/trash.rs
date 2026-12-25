use super::item::Meta;

pub struct Trashed {
    pub id: String,
    pub name: String,
    pub meta: Option<Meta>,
    pub place: String,
    pub count: i32,
    pub at: String,
    pub by: Option<String>,
}

#[derive(Default)]
pub struct Trash {
    pub days: i32,
    pub entries: Vec<Trashed>,
}
