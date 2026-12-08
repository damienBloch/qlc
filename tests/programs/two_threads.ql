fn work@(a: Thread, b: Thread)() {
    print(1);
}

fn main() {
    let first = thread(work@a);
    let second = thread(work@b);
    join(first);
    join(second);
}
