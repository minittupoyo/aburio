# 古いglibcでビルドして、より多くのディストリビューションで動くようにする
FROM ubuntu:22.04 AS build
COPY packaging/linux-deps.sh /tmp/
RUN sh /tmp/linux-deps.sh
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
ENV PATH=/root/.cargo/bin:$PATH
WORKDIR /src
COPY . .
RUN cargo test --locked --release && cargo build --locked --release
RUN cargo install --locked cargo-deb@3.8.0 cargo-generate-rpm@0.21.1
RUN ./packaging/package-linux.sh

FROM scratch
COPY --from=build /src/target/release/aburio /src/LICENSE /src/THIRD_PARTY.md /
COPY --from=build /src/dist/ /
COPY --from=build /src/packaging/aburio.desktop /packaging/
COPY --from=build /src/assets/app/aburio.svg /assets/app/
COPY --from=build /src/assets/LICENSE-material-symbols /src/assets/fonts/LICENSE-* /licenses/
