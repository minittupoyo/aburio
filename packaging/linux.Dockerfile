# 古いglibcでビルドして、より多くのディストリビューションで動くようにする
FROM ubuntu:22.04 AS build
COPY packaging/linux-deps.sh /tmp/
RUN sh /tmp/linux-deps.sh
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
ENV PATH=/root/.cargo/bin:$PATH
WORKDIR /src
COPY . .
RUN cargo test --locked --release && cargo build --locked --release

FROM scratch
COPY --from=build /src/target/release/aburio /src/LICENSE /src/THIRD_PARTY.md /
COPY --from=build /src/assets/LICENSE-material-symbols /src/assets/fonts/LICENSE-* /licenses/
