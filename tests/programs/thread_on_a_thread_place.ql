fn work@(a: Thread)() {
    print(1);
}

fn main() {
    let t = thread(work@a);
    join(t);
}
