//! AppImage review in Lumen.
pub(super) fn tr(text: &str) -> &str {
    match text {
        "Review AppImages on Open" => "Revisar AppImages al abrir",
        "Ask before running an AppImage. Turn this off to use Open With instead. Run AppImage… always asks for confirmation." => "Pide confirmación antes de ejecutar una AppImage. Desactívalo para usar Abrir con. Ejecutar AppImage… siempre pide confirmación.",
        "Run AppImage…" => "Ejecutar AppImage…",
        "Run AppImage?" => "¿Ejecutar la AppImage?",
        "Run" => "Ejecutar",
        "Only run apps you trust. This program has your account’s permissions. It can change files and use the network." => "Ejecuta solo aplicaciones de confianza. Este programa tiene los permisos de tu cuenta. Puede modificar archivos y usar la red.",
        "Make this file executable for my account" => "Dar permiso de ejecución a mi cuenta",
        "This permission stays on the file. Lumen still asks before each run." => "El archivo conserva el permiso. Lumen te preguntará cada vez.",
        "Could not inspect this AppImage. Refresh the folder and try again." => "No se pudo revisar esta AppImage. Actualiza la carpeta y vuelve a intentarlo.",
        "The AppImage exited with an error. Check its requirements. Some apps need FUSE or XWayland." => "La AppImage se cerró con un error. Consulta sus requisitos. Algunas necesitan FUSE o XWayland.",
        "Choose a regular AppImage on local storage, outside the Recycle Bin and without links in its path." => "Elige una AppImage local fuera de la papelera y sin enlaces en la ruta.",
        "The AppImage changed. Refresh the folder and review it again." => "La AppImage cambió. Actualiza la carpeta y revísala de nuevo.",
        "This file has no valid AppImage header. Check the download or use Open With." => "El archivo no tiene una cabecera AppImage válida. Comprueba la descarga o usa Abrir con.",
        "Use a private copy you own, without shared write access or special privileges." => "Usa una copia privada de tu propiedad, sin permisos de escritura compartidos ni privilegios especiales.",
        "Could not allow this AppImage to run. Check its permissions and location." => "No se pudo dar permiso de ejecución a la AppImage. Comprueba sus permisos y su ubicación.",
        "This location does not allow programs to run. Move the AppImage to a local applications folder." => "Esta ubicación impide ejecutar programas. Mueve la AppImage a una carpeta local de aplicaciones.",
        "Rename the file or folder to remove unreadable or hidden characters." => "Cambia el nombre del archivo o de la carpeta para quitar caracteres ilegibles u ocultos.",
        "Could not start the AppImage. Check the download and file permissions." => "No se pudo iniciar la AppImage. Comprueba la descarga y los permisos del archivo.",
        "The system blocked this AppImage. Check file permissions and whether this drive allows programs to run." => "El sistema bloqueó esta AppImage. Comprueba los permisos del archivo y si la unidad permite ejecutar programas.",
        "Check that this AppImage matches your processor and has the required runtime libraries." => "Comprueba que la AppImage sea compatible con tu procesador y disponga de las bibliotecas necesarias.",
        "This AppImage is being written. Wait for the download to finish and try again." => "Se está escribiendo la AppImage. Espera a que termine la descarga y vuelve a intentarlo.",
        _ => text,
    }
}
