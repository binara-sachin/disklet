fn main() {
    println!("disklet {} — work in progress", env!("CARGO_PKG_VERSION"));
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_non_empty() {
        assert!(!env!("CARGO_PKG_VERSION").is_empty());
    }
}
