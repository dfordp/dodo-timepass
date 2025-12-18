use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct AuthContext {
    pub business_id: Uuid,
}
