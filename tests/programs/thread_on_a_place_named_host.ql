fn work@(host)() {
    print(1);
}

fn main() {
    let t = thread(work@host);
    join(t);
}
