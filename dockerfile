# --- Étape de compilation ---
FROM rust:1.75-slim-bookworm as builder

# Installation des dépendances système pour libssh2 et openssl
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    libssh2-1-dev \
    cmake \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /usr/src/libvirt2mqtt
COPY . .

# Compilation en mode release
RUN cargo build --release

# --- Étape finale (Exécution) ---
FROM debian:bookworm-slim

# On installe seulement les bibliothèques partagées nécessaires
RUN apt-get update && apt-get install -y \
    libssh2-1 \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Création d'un utilisateur non-root pour la sécurité
RUN useradd -ms /bin/bash appuser
USER appuser

WORKDIR /app
COPY --from=builder /usr/src/libvirt2mqtt/target/release/libvirt2mqtt .

# On s'attend à ce que la config et la clé soient montées dans /config
CMD ["./libvirt2mqtt", "--config", "/config/config.toml"]
