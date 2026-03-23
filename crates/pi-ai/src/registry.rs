use std::collections::HashMap;
use std::sync::Arc;

use pi_core::Api;

use crate::Provider;

pub type ProviderFactory = Box<dyn Fn() -> Arc<dyn Provider> + Send + Sync>;

pub struct ProviderRegistry {
    providers: HashMap<Api, Arc<dyn Provider>>,
    factories: HashMap<Api, ProviderFactory>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        ProviderRegistry {
            providers: HashMap::new(),
            factories: HashMap::new(),
        }
    }

    pub fn register(&mut self, provider: Arc<dyn Provider>) {
        self.providers.insert(provider.api(), provider);
    }

    pub fn register_factory(&mut self, api: Api, factory: ProviderFactory) {
        self.factories.insert(api, factory);
    }

    pub fn get(&self, api: &Api) -> Option<Arc<dyn Provider>> {
        self.providers.get(api).cloned().or_else(|| {
            self.factories.get(api).map(|f| f())
        })
    }
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

static REGISTRY: std::sync::OnceLock<std::sync::RwLock<ProviderRegistry>> = std::sync::OnceLock::new();

pub fn global_registry() -> &'static std::sync::RwLock<ProviderRegistry> {
    REGISTRY.get_or_init(|| std::sync::RwLock::new(ProviderRegistry::new()))
}

pub fn register_provider(provider: Arc<dyn Provider>) {
    let registry = global_registry();
    if let Ok(mut r) = registry.write() {
        r.register(provider);
    }
}

pub fn get_provider(api: &Api) -> Option<Arc<dyn Provider>> {
    let registry = global_registry();
    registry.read().ok()?.get(api)
}