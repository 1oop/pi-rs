use async_trait::async_trait;
use pi_core::{Api, Model, PiResult};

use crate::{AssistantMessageStream, Context, StreamOptions};

#[async_trait]
pub trait Provider: Send + Sync {
    fn api(&self) -> Api;

    async fn stream(
        &self,
        model: &Model,
        context: &Context,
        options: StreamOptions,
    ) -> PiResult<AssistantMessageStream>;
}