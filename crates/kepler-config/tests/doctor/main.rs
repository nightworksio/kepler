//! `kepler doctor` end to end over Lunarlight's fakes: the secrets come
//! from `FakeSecrets`, every request goes through the real egress policy to
//! a `ScriptedHttp`, names resolve through a `FakeResolver`, and the globs
//! are matched in this crate's own directory. Nothing reads the environment
//! or reaches the network.

#[cfg(test)]
mod checks;
