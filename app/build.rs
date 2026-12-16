fn main() {
    // Открытый ключ и адрес сервера лицензий задаёт сборка выпуска или проверки (ADR-046).
    println!("cargo:rerun-if-env-changed=TYPOGLOT_LICENSE_PUBKEY");
    println!("cargo:rerun-if-env-changed=TYPOGLOT_LICENSE_URL");
    tauri_build::build()
}
