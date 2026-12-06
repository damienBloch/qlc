fn work@(a: Host)() {}

fn main() {
    let t = thread(work@a);
    join(t);
}
