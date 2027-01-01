<div align="center">

<img src="assets/lente.svg" width="88" alt="">

# Lente

Varias cuentas de cualquier sitio web en una sola ventana, cada una con su propia sesión.<br>Ligera, hecha en Rust, para Windows.

[English](README.md) · **Español** · [Português](README.pt.md)

<a href="https://github.com/chaska-dev/lente/releases/latest/download/Lente-Setup.exe"><img src="docs/es/download.svg" alt="Descargar para Windows"></a>

Gratis y de código abierto · Windows 10 y 11 de 64 bits · [Todas las versiones](https://github.com/chaska-dev/lente/releases/latest)

<img src="docs/es/four-accounts.png" width="860" alt="Cuatro cuentas a la vez en Lente">

</div>

## Qué hace

- **Sesiones separadas.** Varias cuentas del mismo sitio, sin cerrar una para entrar a otra. Inicias sesión una vez en cada una.
- **Hasta cuatro a la vez.** Arrastra una cuenta sobre la página y las demás le hacen espacio donde la lleves.
- **Formato PC o celular** para cada cuenta, sin emulador.
- **Ligera.** La app usa unos 13 MB de memoria, más lo que pida cada página. Las cuentas que no miras se suspenden a los 5 minutos y conservan la sesión; tú eliges el tiempo. Solo vuelven a cargarse cuando aprietas Iniciar.
- **Los links van a la cuenta correcta.** Un link de X se abre en tu cuenta de X. Si hay varias, un menú pregunta con cuál; si no hay ninguna, lo abre tu navegador. Ctrl + clic usa siempre el navegador.
- **Mensajes en la esquina que elijas.** Un aviso muestra quién escribió, en qué cuenta y el mensaje. Haz clic para abrir la conversación. Si un sitio solo suena o cuenta los mensajes sin leer, el aviso dice únicamente que hay novedades. Para que WhatsApp muestre el mensaje, activa las notificaciones en sus propios ajustes. Con **Avisos privados**, en Ajustes, solo se ven el nombre y la foto que le pusiste a la cuenta. Las cuentas suspendidas no avisan.
- **Bloqueo con PIN o contraseña**, si lo quieres. Lente la pide al abrir, al presionar Ctrl + L o tras un rato sin usarla. Mientras tanto no se ve ninguna cuenta.
- **Sonido de cada cuenta.** Siléncialo o cambia su volumen, y ve cuáles están sonando.
- **Lista a tu gusto.** Carpetas de colores, separaciones, foto propia y el logo del sitio en la esquina que prefieras.
- **Tema claro u oscuro**, o el mismo de Windows.
- **En inglés, español y portugués.** Usa el idioma de Windows, y puedes cambiarlo en Ajustes.
- **Se actualiza sola** cuando tú se lo pides: avisa arriba y son dos clics.

<table>
<tr>
<td width="50%"><img src="docs/es/drag.png" alt="Arrastra una cuenta y las demás le hacen espacio"></td>
<td width="50%"><img src="docs/es/add.png" alt="Agrega una cuenta de cualquier sitio"></td>
</tr>
<tr>
<td align="center">Arrastra una cuenta y las demás le hacen espacio</td>
<td align="center">Agrega una cuenta de cualquier sitio</td>
</tr>
</table>

<div align="center"><img src="docs/es/dark.png" width="720" alt="Tema oscuro"><br>Tema oscuro</div>

*Las cuentas y páginas de las capturas son inventadas.*

## Instalar

1. Descarga [`Lente-Setup.exe`](https://github.com/chaska-dev/lente/releases/latest/download/Lente-Setup.exe) y ábrelo. No pide permisos de administrador.
2. Elige la carpeta. El instalador revisa si falta WebView2, el componente de Microsoft que muestra las páginas, y solo en ese caso lo instala.

¿Prefieres no instalar? [`lente.exe`](https://github.com/chaska-dev/lente/releases/latest/download/lente.exe) funciona solo, desde cualquier carpeta.

Lente todavía no tiene firma digital, así que Windows puede mostrar "Windows protegió su PC". Para seguir, elige **Más información** y **Ejecutar de todas formas**. Cada versión publica el SHA-256 de sus archivos.

Al actualizar se cambia solo el programa: tus cuentas y sesiones quedan como estaban y no se vuelve a instalar nada que ya tengas.

## Tus datos

Todo queda en tu equipo, en `%LOCALAPPDATA%\Lente`. Lente no ve ni guarda tus contraseñas y no tiene servidor. Para saber si hay una versión nueva consulta GitHub al abrir y una vez al día; se apaga en Ajustes. Quien pueda abrir tu usuario de Windows puede abrir tus sesiones, igual que en un navegador. El bloqueo de Lente se lo impide a un curioso, pero no cifra los datos: no detiene a quien copie los archivos. Las cookies se guardan cifradas con la protección de datos de Windows, ligada a tu usuario; eso no te protege de un virus que se ejecute en tu propia sesión.

SmartScreen, la protección de Microsoft contra sitios peligrosos, está activa y para eso puede consultar a Microsoft las direcciones que visitas.

No automatiza nada: no es un bot ni oculta tu IP.

## Límites

- Solo Windows.
- El modo celular muestra la web móvil del sitio, no su app.
- Al volver a una cuenta suspendida la página se recarga: lo escrito sin enviar se pierde y mientras tanto no recibe avisos.
- Algunos sitios, como Google, pueden rechazar el inicio de sesión dentro de otra app.

## Compilar

Necesitas [Rust](https://rustup.rs) 1.92 o posterior y las Build Tools de Visual Studio con C++.

```powershell
cargo run --release
```

¿Quieres ayudar? Lee [CONTRIBUTING.md](CONTRIBUTING.md) (en inglés).

## Licencia

[MIT](LICENSE). La interfaz usa [Slint](https://slint.dev) bajo su licencia Royalty-free 2.0, que pide mostrar su atribución: está en Ajustes, no la quites. Los nombres y logos de los sitios pertenecen a sus dueños; Lente no está asociada con ellos.
