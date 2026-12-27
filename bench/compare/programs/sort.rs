// Sorting with a function that compares: numbers, then records by a key
// that repeats, with equal ones left in order.
struct Rec {
    key: i64,
    id: i64,
}

fn next(seed: i64) -> i64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn main() {
    let n = 400000;
    let mut seed = 42;
    let mut nums: Vec<i64> = vec![];
    let mut recs: Vec<Rec> = vec![];
    for i in 0..n {
        seed = next(seed);
        nums.push(seed);
        recs.push(Rec { key: seed / 65536 % 1000, id: i });
    }
    nums.sort_by(|a, b| a.cmp(b));
    recs.sort_by(|a, b| a.key.cmp(&b.key));

    let mut sum = 0;
    for i in 0..n as usize {
        sum = (sum * 31 + nums[i] + recs[i].id) % 1000000007;
    }
    println!("{}", sum);
}
