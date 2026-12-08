fn work@(a: Thread)() {}

fn spawner@(a)() {
    let t = thread(work@a);
    join(t);
}

fn main() {}
