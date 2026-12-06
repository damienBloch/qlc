fn work@(a)() {}

fn main() {
    let t = thread(work@host);
    join(t);
}
