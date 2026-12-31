# Django a Rust: plan de migración

Estado: **en marcha** (aprobado el 2026-12-30).
Vive fuera de `docs/` para que no se publique en el sitio. El código, sus
comentarios y sus pruebas siguen en inglés, como el resto del repositorio.

## Qué buscamos

1. **Ahora:** djox acelera proyectos Django reales sin
   cambiar su código.
2. **Medio plazo:** las mismas piezas se usan desde Python y desde Rust, sin
   necesitar Django.

Reglas:

- Django sigue funcionando en cada paso. Cada pieza se activa y se desactiva.
- La referencia es una versión **LTS**: hoy 5.2 (soporte hasta abril de
  2028); después 6.2 (prevista para abril de 2027).
- Primero las pruebas de Django escritas en Rust, después el código.
- Los pasos son pequeños: cada uno se prueba con un comando.

**No es objetivo:** pasar a Rust `contrib`, las migraciones ni `manage.py`. El
admin sigue siendo el de Django; sólo sus plantillas se dibujarían en Rust
(fase 7). Tampoco un fork de Django.

**Sería un fracaso:** código que pasa las pruebas y hace más lento a Django,
o que un desarrollador de Python no puede leer.

## Lo que medimos

Django 5.2 tiene unas 155.000 líneas de Python y 16.768 pruebas.

Tiempo por petición (Python 3.13, sin base de datos, 100 rutas antes de la
vista; una sola máquina, orientativo):

| Petición | Tiempo | Dónde se va, dentro de Django |
|---|---:|---|
| Vista vacía | 97 µs | 26 % en buscar la URL |
| JSON, 50 objetos | 157 µs | 17 % en buscar la URL, 12 % en el codificador JSON |
| Plantilla, 50 filas | 3.064 µs | casi todo en la plantilla y sus filtros |

Conclusiones:

- **Las plantillas son la mayor ganancia posible** fuera del ORM.
- **Una función suelta gana poco en una petición.** El piloto midió entre 3 y
  4 veces menos tiempo por llamada (abajo), pero son 1 a 4 µs cada vez. La
  ganancia grande llega cuando las llama otra pieza en Rust, como las
  plantillas, sin volver a Python entre una y otra.
- **Una API apenas usa plantillas.** Ahí rinden más `.only()`/`.defer()` en el
  carril rápido, ya hecho en la rama `only-defer-fast-lane`, y los
  serializadores.

### Lo que hay hoy en djox

- 3.473 pruebas pasan (base del 2026-12-30), 2.586 de ellas de Django.
- Esas pruebas se copiaron de Django 6.1, que no es LTS. Las de 5.2 se ejecutan
  aparte, con `scripts/django_lts_tests.py` (fase 0).

## Enfoques

| Enfoque | A favor | En contra |
|---|---|---|
| **A. Pieza a pieza (recomendado)**: crates de Rust puro y una capa fina que los conecta con Django | Django funciona siempre; cada paso se prueba solo; los crates ya sirven desde Rust | Conviven las dos versiones durante mucho tiempo |
| B. Fork de Django LTS con módulos cambiados | Control total del código | Hay que mezclar a mano cada parche de seguridad |
| C. Reescribir Django entero en Rust | Sin Python al final | Nada utilizable durante mucho tiempo; se pierden las apps de terceros |

A también conduce a C: si un día hay piezas suficientes, se unen.

## Estructura

```text
crates/djox-utils        Rust puro: fechas, duraciones, números, HTML, texto
crates/djox-urls        Rust puro: buscar y construir URLs
crates/djox-templates   Rust puro: analizar y dibujar plantillas
src/*.rs                la única parte que conoce Python (PyO3)
src/djox/...            la única parte que conoce Django
```

Los crates nuevos **no dependen de PyO3**. Esa es la condición para usarlos
desde Rust. Cada crate se crea cuando llega su fase, no antes.

## Cómo se migra una pieza

1. Copiar la prueba de Django 5.2 a `tests/django_suite/` y pasarla con el
   Django original. Es la referencia.
2. Escribir los mismos casos como pruebas de Rust (`#[cfg(test)]`), con el id
   de la prueba de Django en un comentario. Deben **fallar**.
3. Escribir el código en Rust hasta que pasen.
4. Conectarlo con Python y pasar la prueba de Django contra la versión en Rust.
5. Comparar con el original usando entradas generadas (`rust-anything`).
6. Medir. Se activa en Django sólo si no es más lento; si lo es, queda como
   pieza interna.
7. Actualizar la tabla de estado de este documento.

Las pruebas que dependen de clases o settings de Django se quedan en Python:
pasarlas a Rust probaría un doble, no el comportamiento.

### rust-anything

Probado con la versión 5.3.1 sobre una copia de Django:

- `analyze` bloquea 104 de 195 unidades porque trata a Django como una
  dependencia externa de sí mismo. **Su orden no nos sirve**; usamos el de
  este documento.
- `bridge --force` sí funciona con `dateparse`, `duration`, `dateformat`,
  `html` y `http`.
- **No sabe reproducir `timedelta`** al comparar, así que `gate` falla con las
  duraciones aunque el resultado sea el mismo. Sirve para funciones de texto y
  números; las de fechas se comparan con pruebas propias.
- No puentea funciones con `@keep_lazy` (`escape`, `urlize`, `strip_tags`),
  ni las que reciben `**kwargs`, ni algunas clases. Esas se comparan con
  pruebas propias.
- El código que genera usa `serde_json::Value` para todo. No cumple el estilo
  de djox, así que lo usamos **para comprobar, no para generar** el código
  final.

El ejecutable está en `~/Workspace/djox/.skills/.bin/bin/`. El plugin de Codex
usa ese mismo ejecutable; no hace falta para empezar.

## Fases

| Fase | Qué | Pruebas de Django | Qué se gana | Estado |
|---|---|---:|---|---|
| 0 | Pruebas de Django 5.2 ejecutándose en 5.2, junto a las de 6.1 | 2.414 | Referencia LTS | **hecho** |
| 1 | Piloto: `duration`, `dateparse` | 29 | Validar el método completo | **hecho** |
| 2 | `dateformat`, `numberformat`, `html`, `text`, `http`, `encoding`, `safestring` | 157 | Base de las plantillas | **hecho** (`safestring` y `force_str`, a propósito, se quedan en Django) |
| 3 | Serializadores de DRF (sólo lectura) | las de DRF que apliquen | Medido: el serializador, 2,5 veces más rápido | **hecho** |
| 4 | Caché de Redis | las de `cache` que apliquen | Medido: 1,6 veces por lectura, 3,4 con 8 hilos | síncrona: **hecho**; asíncrona, cuando haga falta |
| 5 | URLs: buscar y `reverse()` | 156 | Hasta un 26 % en vistas ligeras | pendiente |
| 6 | Plantillas | 1.440 | La mayor ganancia en páginas HTML | pendiente |
| 7 | El admin de Django dibujado con nuestras plantillas | por contar | Base de un posible `djox-admin` | pendiente |
| 8 | Petición y respuesta HTTP | 84 | Base para usarlo sin Django | pendiente |
| 9 | SQL: `Query` y compilador | 702 | ORM desde Rust, sin Django | pendiente |

Las cifras cuentan las funciones `test_*` de cada módulo o carpeta en Django
5.2. No todas podrán pasarse a Rust.

Decisiones que se toman al llegar, con datos:

- **Fase 4: primero la síncrona** (decidido el 2026-12-30). El plan ponía antes
  la asíncrona, pero al contar las llamadas de proyectos reales salieron unas
  1.800 síncronas y ninguna asíncrona.
  **Los bloqueos no necesitan Rust:** el `Lock` de `redis-py` ya tiene dueño y
  sólo borra el suyo.
- **Fase 5:** las rutas con `re_path()` usan expresiones regulares de Python;
  las que Rust no soporte se quedan en Django.
- **Fase 6: motor propio, con el núcleo en Rust puro** (decidido el 2026-12-30).
  Ya existe
  [django-rusty-templates](https://github.com/LilyFirefly/django-rusty-templates)
  (BSD-3, activo, experimental), pero no encaja con el objetivo 2: analizar y
  dibujar una plantilla usa tipos de Python en todas partes, así que no sirve
  desde Rust solo. Además pide Rust 1.99, no usa `abi3` (haría falta un
  paquete por versión de Python) y le faltan, entre otras, `with`, `regroup`,
  `static`, `trans` y las etiquetas propias completas. Sirve como referencia.
  Conclusión sacada de leer su código; no se ha ejecutado ni medido.
- **Fase 9:** `CLAUDE.md` dice que un segundo generador de SQL en Rust no da
  velocidad, y sigue siendo cierto dentro de Django. Sólo se justifica para
  el objetivo 2.

## Qué se usa de verdad

Buscando importaciones en cinco proyectos reales (2026-12-30):

- **En ninguno:** `flatpages`, `redirects`, `sitemaps`, `syndication` y `gis`.
  No se migran.
- **En casi todos:** DRF, ORM, `auth`, `admin`, caché, `utils`, URLs. DRF es lo
  más importado después de las pruebas y el ORM.
- **Plantillas:** cuatro de los cinco tienen, dos de ellos con cientos.

## Resultados

### Fase 1: duraciones (2026-12-30)

`duration_string`, `duration_iso_string`, `duration_microseconds` y
`parse_duration`, en `crates/djox-utils` y `djox.utils`.

| Función | Django | Rust |
|---|---:|---:|
| `duration_string` | 1.047 ns | 358 ns |
| `duration_iso_string` | 1.164 ns | 358 ns |
| `duration_microseconds` | 173 ns | 167 ns |
| `parse_duration("3 01:03:05.012345")` | 4.922 ns | 1.057 ns |
| `parse_duration("P3DT01H03M05.5S")` | 6.229 ns | 1.845 ns |

Las 26 pruebas de Django 5.2 pasan sin cambios (sólo la línea que importa).
100.000 textos y más de 8.000 duraciones generadas dan lo mismo que Django,
errores incluidos.

Para probarlo:

```sh
cargo test -p djox-utils
uv run pytest tests/django_suite/utils_tests tests/unit
```

### Fase 0: pruebas de Django 5.2 LTS (2026-12-30)

```sh
python3 scripts/django_lts_tests.py
```

Descarga las pruebas de Django 5.2 y las ejecuta sin cambios sobre djox: 2.325
pasan, 77 se saltan y 9 son diferencias conocidas, cada una con su motivo en
`scripts/django_lts/known_failures.toml`. También corre en CI.

Encontró un error real, ya corregido: en 5.2, `asave()` de djox rechazaba las
opciones por posición, que Django todavía acepta.

**Cuidado al probar otra versión de Django:** `uv run --with "django~=5.2.0"
pytest` puede ejecutar la versión del proyecto (6.1). Hay que usar `python -m
pytest`. La CI usaba la primera forma; ya está cambiada.

### Fase 1: fechas (2026-12-30)

`parse_date`, `parse_time` y `parse_datetime`. Python ya lee muy rápido las
fechas ISO, porque su `fromisoformat()` está en C:

| Texto | Django | Rust |
|---|---:|---:|
| `2012-04-23` | 121 ns | 150 ns |
| `2012-04-23T09:15:00` | 132 ns | 261 ns |
| `2012-04-23T10:20:30.400+02:30` | 174 ns | 679 ns |
| `2012-4-9` | 2.153 ns | 335 ns |
| `2012-4-9 4:8:16-0320` | 4.810 ns | 1.220 ns |

**No conviene activarlas en Django**: las fechas ISO, las habituales, salen más
lentas. Quedan como pieza para Rust.

Las reglas de `fromisoformat()` cambian incluso entre versiones menores de
Python (3.14.1 y 3.14.8 no leen igual). djox se lo pregunta al Python en uso
una vez, y las guarda (`IsoRules`).

### Fase 2: `http` (2026-12-30)

12 funciones de `django.utils.http`:

| Función | Django | Rust |
|---|---:|---:|
| `http_date` | 1.753 ns | 256 ns |
| `parse_http_date` | 2.466 ns | 119 ns |
| `parse_etags` | 2.695 ns | 194 ns |
| `quote_etag` | 1.084 ns | 97 ns |

Fuera a propósito: `url_has_allowed_host_and_scheme`, que es un control de
seguridad y depende de `urlsplit()`, distinto entre versiones menores de
Python; y `urlencode` y `parse_header_parameters`, que dependen de objetos de
Python.

### Fase 2: `html`, `text` y `numberformat` (2026-12-30)

16 funciones, piezas para el motor de plantillas. Por llamada, de Django a
Rust: `wrap` 57,8 a 6,6 µs, `linebreaks` 4,8 a 0,9 µs, `slugify` 2,7 a 0,9 µs.
**Sin ganancia sueltas:** `capfirst`, `avoid_wrapping` y `escape` en textos
largos.

Lo que depende de la versión de Unicode de Python (mayúsculas, acentos) se lo
preguntamos a Python. Se quedan en Django `strip_tags`, `urlize`,
`json_script`, `format_html` y recortar HTML.

### Fase 2: `dateformat` y `encoding` (2026-12-30)

`djox.utils.dateformat` (`format`, `time_format`) y `djox.utils.encoding`
(`iri_to_uri`, `uri_to_iri`, `escape_uri_path`, `filepath_to_uri`,
`repercent_broken_unicode`). Django 5.2, Python 3.13, mejor de 9 repeticiones
en una sola máquina:

| Llamada | Django | Rust |
|---|---:|---:|
| `format(fecha, "N j, Y, P")` | 9,5 µs | 3,3 µs |
| `format(fecha, "d/m/Y H:i")` | 8,3 µs | 0,93 µs |
| `format(día, "Y-m-d")` | 4,8 µs | 0,57 µs |
| `time_format(hora, "H:i")` | 3,1 µs | 0,43 µs |
| `format(fecha sin zona, "U")` | 2,5 µs | 2,6 µs |
| `iri_to_uri` (ruta ASCII) | 446 ns | 176 ns |
| `iri_to_uri` (ruta con acentos) | 1,3 µs | 0,30 µs |
| `uri_to_iri` (ruta ASCII) | 372 ns | 293 ns |
| `uri_to_iri` (con `%C3%BC`) | 2,2 µs | 0,44 µs |

- **Pruebas:** las de Django 5.2 de `dateformat` pasan sin cambios; de
  `encoding` sólo las de estas funciones (una adaptada, porque comprobaba cómo
  está escrita por dentro).
- **Comparación:** 250.000 casos generados por función (7 funciones) dan lo
  mismo que Django, errores incluidos.
- **Se quedan en Django, dentro de `format()`:** subclases de `date`, `time` y
  `datetime`; zonas que no sean `timezone` o `ZoneInfo`; desfases con
  microsegundos; `U` sin zona (manda el reloj de la máquina); `r` y `U` de un
  día sin hora; `r`, `c` y `U` de una hora repetida o inexistente; y los
  errores.
- **No se portan:** `force_str`, `force_bytes`, `smart_str`, `smart_bytes`,
  `punycode`, `SafeString` y `mark_safe`. Son comprobaciones de tipo sobre
  objetos de Python (o llamadas a su código en C): no hay trabajo de texto que
  ahorrar, y cruzar a Rust costaría más.
- **Una diferencia conocida:** la zona horaria sólo se pide si el formato la
  usa. Con un `TIME_ZONE` inválido puesto con `override_settings`, Django falla
  con cualquier formato y djox sólo con los que la usan.

### Medido: un listado de DRF (2026-12-30)

50 objetos de 7 campos y un objeto relacionado, Django 5.2, SQLite en memoria,
sin djox y sin autenticación:

| Parte | Tiempo | |
|---|---:|---:|
| Petición completa | 2.257 µs | 100 % |
| Serializador (de objetos a diccionarios) | 1.020 µs | 45 % |
| Consulta y creación de objetos | 670 µs | 30 % |
| `count()` de la paginación | 99 µs | 4 % |
| Codificar el JSON | 58 µs | 3 % |

El serializador es la parte más cara. En una API pesa más que las plantillas,
así que va antes que ellas (fase 3).

### Fase 3: serializadores de DRF (2026-12-30)

`djox.rest_framework` tiene `ModelSerializer` y `Serializer`: se cambia el
`import` y `.data` da lo mismo. El mismo listado de antes, en Django 6.1, con
un JSON idéntico byte a byte en los tres casos:

| | Django y DRF | con los serializadores de djox | con todo djox |
|---|---:|---:|---:|
| Petición completa | 2.230 µs | 1.674 µs | 1.318 µs |
| Serializador | 1.001 µs | 400 µs | 380 µs |
| Consulta y creación de objetos | 700 µs | 714 µs | 176 µs |

(Las dos primeras columnas usan SQLite en memoria; la última, un archivo.)

- **Pruebas:** las 1.580 de DRF 3.18.3 dan lo mismo con y sin djox. Las de
  djox pasan en Django 5.2, 6.0 y 6.1 con SQLite, y en 6.1 con Postgres 16.
- **Memoria:** estable tras 12.000 serializadores.
- **Sin probar:** un proyecto real.
- **Diferencias conocidas:** una propiedad que lanza `AttributeError` o
  `KeyError` se ejecuta dos veces; si se cambian los campos o la zona horaria
  a mitad de una lista, no se nota hasta la siguiente; y los `traceback` de
  los errores no son iguales.

### Medido: la caché de Redis (2026-12-30)

Django 5.2, `redis-py` con `hiredis`, Redis 7.4 en la misma máquina:

| Operación | Valor pequeño (46 bytes) | Valor grande (5,8 KB) |
|---|---:|---:|
| `cache.get()` de Django | 90 µs | 141 µs |
| `GET` con `redis-py` | 69 µs | 72 µs |
| `GET` sin cliente (red y servidor) | 36 µs | 41 µs |
| `pickle.loads()` | 0,4 µs | 47 µs |
| `cache.aget()` de Django | 210 µs | sin medir |

- Rust sólo puede quitar lo que hay por encima de la red: unos 50 µs por
  lectura pequeña. Con Redis en otra máquina, la red pesa más y se gana menos.
- **Leer de una vez gana mucho más que cualquier cliente:** 50 claves con
  `get_many()` tardan 347 µs; con 50 `get()`, 6.456 µs (18 veces más).

### Fase 4: la caché de Redis (2026-12-30)

`djox.cache.RedisCache`: se cambia la línea `BACKEND` y nada más. El cliente es
un crate propio, `djox-redis`, en Rust puro. Django 6.1, `redis-py` 8.2 con
`hiredis`, Redis 7.4 en la misma máquina:

| | Django | djox |
|---|---:|---:|
| `cache.get()` | 89 µs | 55 µs |
| de ellos, CPU | 59 µs | 25 µs |
| `cache.set()` | 94 µs | 58 µs |
| `get_many()` de 50 claves | 268 µs | 227 µs |
| Lecturas por segundo con 8 hilos | 13.900 | 46.500 |

- **Pruebas:** las de Redis de Django 6.1 pasan con djox (una adaptada, por el
  nombre de la clase). Las de Django 5.2 dan lo mismo que con el suyo, salvo
  dos que comprueban ese nombre. Las propias pasan con Django 5.2, 6.0 y 6.1 y
  `redis-py` 5, 6, 7 y 8.
- **Cuidado con apartarse en silencio:** Django 6.1 añade un ajuste
  (`driver_info`) y la primera versión lo dejaba todo a `redis-py` sin avisar.
  Se vio al medir; ahora una prueba falla si Rust no se usa.
- **Diferencias conocidas:** en `docs/cache.md`.
- **Sin probar:** un proyecto real, y Redis en otra máquina.
