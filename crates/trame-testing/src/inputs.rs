//! Many small inputs.

/// Every word of at most this many letters, the shortest first.
pub fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

/// Bytes with 64 zeros after them, for what reads past what it asks.
pub fn long(bytes: &[u8]) -> Vec<u8> {
    [bytes, &[0; 64]].concat()
}

/// What is said of each of these items, found on four threads.
pub fn together<T: Sync, R: Send>(items: &[T], said: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|scope| {
        let parts = items.chunks(items.len().div_ceil(4).max(1));
        let parts: Vec<_> = parts
            .map(|part| scope.spawn(|| part.iter().map(&said).collect::<Vec<R>>()))
            .collect();
        let found = parts.into_iter().map(|part| part.join().unwrap());
        found.flatten().collect()
    })
}
