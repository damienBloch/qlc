fn work@(host: Thread)() {
    print(1);
}

fn main() {
    let t = thread(work@host);
    join(t);
}
