use redis::{Client, Connection};

pub struct RedisClient {
    client: Client,
    connection: Connection,
}

impl RedisClient {
    pub fn new() -> Result<Self, String> {
        let client = Client::open("redis://gemini:wV*63Mn9M0$@31rKw8bT!wTnBW1%rAWUda255tcy!7^jN%w^1Qf5aSWY&r6Qjkr7@127.0.0.1/")
            .map_err(|_| "Redis: Unable to create redis client".to_string())?;
        let connection = client
            .get_connection()
            .map_err(|_| "Redis: Unable to connect to redis client".to_string())?;

        Ok(Self { client, connection })
    }

    fn get_ratelimit(&mut self, store: String, key: String) -> Result<bool, String> {
        let stored = redis::cmd("GET")
            .arg(format!("rl_{store}:{key}"))
            .query::<Option<String>>(&mut self.connection);

        match stored {
            Ok(stored) => Ok(stored.is_some()),
            Err(e) => {
                eprintln!("{:?}", e);
                Err("Redis: could not retrieve ratelimit".to_string())
            }
        }
    }

    fn add_ratelimit(&mut self, store: String, key: String, ttl: u32) -> Result<(), String> {
        let key = format!("rl_{store}:{key}");

        let _: () = redis::cmd("SETEX")
            .arg(key.clone())
            .arg(ttl)
            .arg("rate-limited")
            .query(&mut self.connection)
            .map_err(|e| {
                eprintln!("{:?}", e);
                "Redis: [ratelimit] unable to store value".to_string()
            })?;

        Ok(())
    }

    pub fn get_linkshare_ratelimit(&mut self, fp: String) -> Result<bool, String> {
        self.get_ratelimit("linkshare".to_string(), fp)
    }

    pub fn add_linkshare_ratelimit(&mut self, fp: String) -> Result<(), String> {
        self.add_ratelimit("linkshare".to_string(), fp, 43200)
    }
}
