fn main() {
    let x = 1;
    @host {
        let x = 2;
        print(x);
    }
    print(x);
}
