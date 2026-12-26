# RustCursor

Una alternativa libre y gratuita a Mouse X, para Windows 10 y 11. Está hecha en Rust y tiene un
daemon chiquito que queda en la bandeja del sistema. La ventana solo existe mientras la tenés abierta.

## Instalar

Bajá `RustCursor-Setup.exe` desde la página de *Releases* y ejecutalo. Se instala en tu usuario, sin
pedir permisos de administrador, y se desinstala desde *Aplicaciones instaladas*.

El instalador no está firmado, así que Windows puede mostrar SmartScreen. Tocá *Más información* y
después *Ejecutar de todas formas*.

## Qué podés hacer

- **Biblioteca:** tus paquetes en una lista. Doble clic para aplicar un cursor. Podés armar carpetas,
  marcar favoritos, seleccionar varios a la vez y moverlos o borrarlos de a grupo. "Ver como" cambia el
  tamaño de las filas o muestra detalles.
- **Probar y mezclar:** tocá una fila para desplegarla. Si pasás el mouse por las casillas, el cursor
  se prueba ahí mismo. Si hacés clic en una casilla, elegís otro cursor para esa apariencia. Los paquetes
  que bajaste no se tocan: se crea una copia para mezclar.
- **Crear:** subí una imagen PNG o GIF para cada una de las 13 apariencias. Las que dejes vacías usan la
  de Windows.
- **Explorar:** una galería de temas de [Pling / KDE Store](https://www.pling.com/browse?cat=107), con
  búsqueda, filtros y miniaturas. Los temas de Linux (XCursor) se convierten solos a `.cur` y `.ani`,
  incluidas las animaciones.
- **Importar:** arrastrá archivos `.cur`, `.ani`, `.zip` o `.tar.*`, o pegá un enlace directo.
- **Catálogos:** en Ajustes podés agregar un catálogo JSON, con una URL https o la ruta a un archivo.

## Restaurar los cursores

Si algo sale mal, tenés varias formas de volver a los cursores de Windows:

- El atajo **Ctrl + Alt + Shift + R**.
- El comando `cursor-daemon.exe --restore`, que funciona con o sin el daemon corriendo.
- En la bandeja, **Salir (restaura cursores)**.
- Cerrar sesión o apagar la PC.

Si matás el proceso a la fuerza, los cursores que tenías puestos quedan. Ahí usá el comando de arriba.

## Compilar

Necesitás Rust 1.88 o más nuevo y las Build Tools de Visual Studio con C++.

```powershell
cargo build --release
cargo test -p cursor-core
```

`cursor-daemon.exe` y `cursor-ui.exe` tienen que quedar en la misma carpeta. Si querés el instalador,
hace falta [NSIS 3](https://nsis.sourceforge.io) y después corrés `makensis installer\rustcursor.nsi`.

## Datos

Todo queda en `%APPDATA%\RustCursor\`: la configuración, una copia de respaldo, los paquetes y la caché.

## Limitaciones

- Solo se manejan los 13 roles del sistema.
- Sin autenticación, la API de GitHub deja hacer pocas consultas. Por eso las respuestas se guardan una hora.
- El filtro de animados es una búsqueda de texto, así que no detecta todos los temas animados.
- No se pueden abrir archivos `.7z`, `.rar` ni `.deb`.

## Licencia

MIT © 2026 pekelyx. Mirá el archivo [LICENSE](LICENSE).
