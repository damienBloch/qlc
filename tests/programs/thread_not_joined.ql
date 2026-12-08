fn work@(a: Thread)() {}

fn main() {
    let t = thread(work@a);
}
