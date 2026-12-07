//! Windows'ta .exe dosyasına uygulama simgesini ve dosya özelliklerini (Eqo Legato) gömer.
//! Diğer sistemlerde hiçbir şey yapmaz.

fn main() {
    println!("cargo:rerun-if-changed=eqo-legato.rc");
    println!("cargo:rerun-if-changed=../../assets/icon/eqo-legato.ico");
    if let Err(e) = embed_resource::compile("eqo-legato.rc", embed_resource::NONE).manifest_required() {
        // Simge gömülemezse derleme durmaz; uygulama pencere simgesini yine kendisi ayarlar.
        println!("cargo:warning=Windows simgesi gömülemedi: {e:?}");
    }
}
