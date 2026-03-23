use std::time::Duration;
use tokio::time::sleep;

pub struct RetryConfig {
    pub max_retries: u32,
    pub initial_delay_ms: u64,
    pub max_delay_ms: u64,
    pub multiplier: f64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        RetryConfig {
            max_retries: 3,
            initial_delay_ms: 1000,
            max_delay_ms: 30000,
            multiplier: 2.0,
        }
    }
}

impl RetryConfig {
    pub fn new(max_retries: u32) -> Self {
        Self {
            max_retries,
            ..Default::default()
        }
    }

    pub fn with_initial_delay(mut self, delay_ms: u64) -> Self {
        self.initial_delay_ms = delay_ms;
        self
    }

    pub fn with_max_delay(mut self, delay_ms: u64) -> Self {
        self.max_delay_ms = delay_ms;
        self
    }
}

pub async fn retry<F, T, E, Fut>(config: &RetryConfig, mut operation: F) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, E>>,
    E: std::fmt::Debug,
{
    let mut delay = config.initial_delay_ms;

    for attempt in 0..=config.max_retries {
        match operation().await {
            Ok(result) => return Ok(result),
            Err(e) => {
                if attempt == config.max_retries {
                    return Err(e);
                }
                
                tracing::warn!(
                    "Retry attempt {}/{} failed: {:?}, waiting {}ms before retry",
                    attempt + 1,
                    config.max_retries,
                    e,
                    delay
                );
                
                sleep(Duration::from_millis(delay)).await;
                
                delay = ((delay as f64) * config.multiplier).min(config.max_delay_ms as f64) as u64;
            }
        }
    }

    operation().await
}

pub async fn retry_with_backoff<F, T, E, Fut>(
    max_retries: u32,
    operation: F,
) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, E>>,
    E: std::fmt::Debug,
{
    retry(&RetryConfig::new(max_retries), operation).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_retry_success_on_first_try() {
        let mut attempts = 0;
        let result = retry(&RetryConfig::new(3), || {
            attempts += 1;
            async { Ok::<i32, &str>(42) }
        })
        .await;
        
        assert_eq!(result, Ok(42));
        assert_eq!(attempts, 1);
    }

    #[tokio::test]
    async fn test_retry_success_after_failure() {
        let mut attempts = 0;
        let result = retry(&RetryConfig::new(3), || {
            attempts += 1;
            async move {
                if attempts < 2 {
                    Err("temporary error")
                } else {
                    Ok::<i32, &str>(42)
                }
            }
        })
        .await;
        
        assert_eq!(result, Ok(42));
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn test_retry_exhausted() {
        let mut attempts = 0;
        let result: Result<i32, &str> = retry(&RetryConfig::new(2), || {
            attempts += 1;
            async { Err("persistent error") }
        })
        .await;
        
        assert!(result.is_err());
        assert_eq!(attempts, 3);
    }
}