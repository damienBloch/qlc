fn work@(a: Thread, b: Thread)() {
    print(1);
    let x = 4;
    @a {
        let d = sim_device();
        delete(d);
        print(x);
    }
    @(a, b) {
        print(3);
    }
}

fn main() {
    let first = thread(work@a);
    let second = thread(work@b);
    join(first);
    join(second);
}
