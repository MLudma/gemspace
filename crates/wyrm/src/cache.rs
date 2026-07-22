use std::sync::Arc;
use std::time::Instant;

use bytes::Bytes;
use mini_moka::sync::Cache as MokaCache;

const COMPRESS_THRESHOLD: usize = 4096;

pub enum CachedBody {
    Raw(Bytes),
    Compressed(Bytes),
}

impl CachedBody {
    pub fn from_body(body: Bytes) -> Self {
        if body.len() > COMPRESS_THRESHOLD {
            match zstd::encode_all(&body[..], 0) {
                Ok(c) => CachedBody::Compressed(Bytes::from(c)),
                Err(_) => CachedBody::Raw(body),
            }
        } else {
            CachedBody::Raw(body)
        }
    }

    pub fn materialise(&self) -> std::io::Result<Bytes> {
        match self {
            CachedBody::Raw(b) => Ok(b.clone()),
            CachedBody::Compressed(b) => zstd::decode_all(&b[..]).map(Bytes::from),
        }
    }

    pub fn stored_len(&self) -> usize {
        match self {
            CachedBody::Raw(b) | CachedBody::Compressed(b) => b.len(),
        }
    }
}

pub struct Entry {
    pub body: CachedBody,
    pub status: u16,
    pub meta: String,
    pub expires_at: Instant,
}

pub struct Cache {
    inner: MokaCache<String, Arc<Entry>>,
}

impl Cache {
    pub fn new(max_bytes: u64) -> Self {
        let inner = MokaCache::builder()
            .weigher(|_key: &String, val: &Arc<Entry>| {
                u32::try_from(val.body.stored_len() + val.meta.len()).unwrap_or(u32::MAX)
            })
            .max_capacity(max_bytes)
            .build();
        Self { inner }
    }

    pub fn get(&self, key: &str) -> Option<Arc<Entry>> {
        let entry = self.inner.get(&key.to_owned())?;
        if Instant::now() >= entry.expires_at {
            self.inner.invalidate(&key.to_owned());
            return None;
        }
        Some(entry)
    }

    pub fn put(&self, key: String, entry: Arc<Entry>) {
        self.inner.insert(key, entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn large_body() -> Bytes {
        Bytes::from(vec![b'x'; COMPRESS_THRESHOLD + 1])
    }

    #[test]
    fn small_body_stays_raw() {
        let body = Bytes::from("# hello");
        let cached = CachedBody::from_body(body.clone());
        assert!(matches!(cached, CachedBody::Raw(_)));
        assert_eq!(cached.materialise().unwrap(), body);
    }

    #[test]
    fn large_body_is_compressed_and_smaller() {
        let body = large_body();
        let cached = CachedBody::from_body(body.clone());
        assert!(matches!(cached, CachedBody::Compressed(_)));
        assert!(cached.stored_len() < body.len());
    }

    #[test]
    fn compressed_body_round_trips() {
        let body = large_body();
        let cached = CachedBody::from_body(body.clone());
        let got = cached.materialise().unwrap();
        assert_eq!(got, body);
    }

    #[test]
    fn insert_and_get_round_trip_small() {
        let cache = Cache::new(1024 * 1024);
        let raw = Bytes::from("# hello");
        let entry = Arc::new(Entry {
            body: CachedBody::from_body(raw.clone()),
            status: 20,
            meta: "text/gemini; charset=utf-8".to_owned(),
            expires_at: Instant::now() + Duration::from_secs(60),
        });
        cache.put("/hello".to_owned(), entry);
        let got = cache.get("/hello").unwrap();
        assert_eq!(got.body.materialise().unwrap(), raw);
        assert_eq!(got.status, 20);
    }

    #[test]
    fn insert_and_get_round_trip_large() {
        let cache = Cache::new(1024 * 1024);
        let raw = large_body();
        let entry = Arc::new(Entry {
            body: CachedBody::from_body(raw.clone()),
            status: 20,
            meta: "text/gemini".to_owned(),
            expires_at: Instant::now() + Duration::from_secs(60),
        });
        cache.put("/large".to_owned(), entry);
        let got = cache.get("/large").unwrap();
        assert_eq!(got.body.materialise().unwrap(), raw);
    }

    #[test]
    fn expired_entry_returns_none_and_invalidates() {
        let cache = Cache::new(1024 * 1024);
        let entry = Arc::new(Entry {
            body: CachedBody::Raw(Bytes::from("expired")),
            status: 20,
            meta: "text/gemini".to_owned(),
            expires_at: Instant::now().checked_sub(Duration::from_secs(1)).unwrap(),
        });
        cache.put("/expired".to_owned(), entry);
        assert!(cache.get("/expired").is_none());
        assert!(cache.inner.get(&"/expired".to_owned()).is_none());
    }
}
