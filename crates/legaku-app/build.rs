//! Menanam ikon dan keterangan versi ke berkas .exe. Manifestnya sudah dari GPUI. Di sistem lain tidak
//! melakukan apa pun.

fn main() {
    println!("cargo:rerun-if-changed=assets/legaku.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/legaku.ico");
        for (key, value) in
            [("ProductName", "Legaku"), ("FileDescription", "Legaku"), ("CompanyName", "Arunevi"), ("OriginalFilename", "legaku.exe")]
        {
            resource.set(key, value);
        }
        resource.compile().expect("keterangan .exe harus bisa ditanam");
    }
}
