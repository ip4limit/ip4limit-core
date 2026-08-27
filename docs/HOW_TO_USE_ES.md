# Guía de uso de ip4limit

> Un servicio IPv4 pequeño y rápido para proteger operaciones costosas del backend.

## El problema que resuelve

Las descargas grandes y la generación de archivos pueden consumir mucho ancho de banda y CPU cuando el tráfico procedente de una IPv4 pública se dispara. Antes de iniciar ese trabajo, el backend entrega la IPv4 del cliente a ip4limit.

Estos son límites de protección del backend, no cuotas por usuario. ip4limit no presupone que una IPv4 represente a una sola persona: una NAT compartida de una universidad, empresa u operador puede representar a miles de usuarios legítimos.

![Flujo de decisión de ip4limit](../static/ip4limit-flow.svg)

- `200 OK`: la dirección está dentro del límite o el servicio está en modo `observe`; continúa la lógica normal.
- `429 Too Many Requests`: superó el límite en modo `enforce`; bloquea la descarga o la operación costosa.
- Si no hay respuesta, recomendamos esperar como máximo 100 ms y continuar normalmente (fail open).

`/health` siempre devuelve `200 OK` sin consumir cuota. Las direcciones IPv6 y las direcciones no válidas se rechazan.

ip4limit no descarga archivos, no actúa como proxy de tráfico ni toma decisiones sobre tu aplicación. Solo entrega al backend un `200` o `429` rápido; el backend decide qué hacer después.

## Cómo funciona

```text
window_id = unix_timestamp_seconds / INTERVAL
```

Por cada IPv4 solamente se guardan el `window_id` actual y el `count`. Las primeras `LIMIT` solicitudes reciben `200`; las siguientes reciben `429`. El contador se reinicia cuando esa dirección vuelve en una ventana nueva.

No existen temporizadores por IP ni se almacenan marcas de tiempo de cada solicitud.

## Configuración recomendada para un solo servidor

Un único proceso de ip4limit es suficiente para este caso de uso. No necesitas alta disponibilidad cuando un fallo temporal del limitador debe permitir que la lógica normal del backend continúe.

Mantén ip4limit en una red privada. Solo el backend de confianza debe poder llamarlo. Algunas ubicaciones adecuadas son:

- El mismo servidor mediante una red privada de contenedores
- `127.0.0.1` cuando se ejecuta directamente en el host
- Una subred VPC privada protegida mediante reglas de firewall

No expongas `/check/{ipv4}` a Internet. Un cliente público podría enviar direcciones arbitrarias y alterar los contadores de otros usuarios.

## Opciones de instalación

### 1. Ejecutar la imagen oficial

La imagen oficial es [`kimc1992/ip4limit-core`](https://hub.docker.com/repository/docker/kimc1992/ip4limit-core/general). En producción recomendamos fijar la versión para obtener despliegues reproducibles.

```bash
docker pull kimc1992/ip4limit-core:0.2.0
docker network create backend-private

docker run -d \
  --name ip4limit \
  --restart unless-stopped \
  --network backend-private \
  -e LIMIT=10000 \
  -e INTERVAL=60 \
  -e MODE=enforce \
  kimc1992/ip4limit-core:0.2.0
```

Conecta el backend a `backend-private` y llama a `http://ip4limit:3000`. No hace falta publicar el puerto.

Solo para pruebas locales, publica el servicio en la interfaz de loopback:

```bash
docker run --rm \
  -e LIMIT=10000 \
  -e INTERVAL=60 \
  -e MODE=enforce \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.2.0
```

La versión documentada actualmente es `0.2.0`. Puedes sustituirla por `latest` si esa etiqueta está publicada y quieres seguir automáticamente versiones futuras. Para producción se recomienda una etiqueta numerada.

### 2. Ejecutar la imagen oficial en Kubernetes

Después de clonar el repositorio, aplica el manifiesto compartido:

```bash
kubectl apply -f docs/kubernetes.yaml
```

El manifiesto utiliza la imagen oficial `0.2.0`, una réplica, un servicio `ClusterIP` privado, sondas de salud, límites de recursos y ejecución sin root. El backend llama a `http://ip4limit:3000` dentro del clúster. No crees un Ingress o LoadBalancer público.

### 3. Clonar y compilar

Requiere Rust 1.86 o posterior.

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=10000 INTERVAL=60 MODE=enforce ./target/release/ip4limit
```

Para crear una imagen local en su lugar:

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
docker build -t ip4limit:local .
```

## Configuración

| Variable | Obligatoria | Predeterminado | Descripción |
| --- | --- | --- | --- |
| `LIMIT` | Sí | — | Solicitudes permitidas por IPv4 y ventana |
| `INTERVAL` | Sí | — | Duración de la ventana en segundos; mayor que 0 |
| `PORT` | No | `3000` | Puerto de escucha IPv4 |
| `MODE` | No | `enforce` | `observe` informa sin rechazar; `enforce` devuelve `429` |
| `BLOCKED_WEBHOOK_URL` | No | — | URL HTTP(S) llamada cuando una IP supera el límite por primera vez en una ventana |

Una configuración no válida provoca un error claro durante el arranque.

`LIMIT` es un límite de protección del backend, no una cuota por usuario. Calcúlalo a partir del coste de una operación aceptada y del trabajo que el backend puede soportar con seguridad durante `INTERVAL`. Ten en cuenta también universidades, empresas, NAT de operadores y otras redes donde muchos usuarios comparten una IPv4 pública. Los valores de ejemplo `LIMIT=10000` e `INTERVAL=60` no son valores predeterminados universales para producción.

Para un despliegue seguro, empieza con `MODE=observe` y configura `BLOCKED_WEBHOOK_URL`. El limitador sigue contando y envía el webhook una vez cuando una IPv4 supera por primera vez el límite en cada ventana, pero todas las comprobaciones devuelven `200`. Después de revisar el tráfico real de IP compartidas, cambia a `MODE=enforce` para devolver `429`. Los valores de modo desconocidos impiden el arranque. El modo de observación sin webhook está permitido, pero muestra una advertencia porque los eventos de exceso no son visibles externamente.

## Llamar a la API

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
curl -i http://127.0.0.1:3000/health
```

`/health` comprueba el estado del servicio sin consumir cuota. Con `LIMIT=2`, una misma dirección IPv4 recibe:

```text
Solicitud 1 → 200 OK
Solicitud 2 → 200 OK
Solicitud 3 → 429 Too Many Requests
Solicitud 4 → 429 Too Many Requests
```

Cada dirección IPv4 tiene un contador independiente.

El backend debe obtener la IPv4 real desde un proxy o una configuración de servidor de confianza. `/check/{ipv4}` solo debe estar disponible en una red privada.

## Lógica recomendada para el backend

Lee la dirección real del cliente en el backend de confianza, comprueba que sea IPv4 y llama a:

```text
GET http://ip4limit:3000/check/{client_ipv4}
```

Usa un tiempo de espera total corto. Se recomienda un máximo de **100 ms** cuando la disponibilidad de la aplicación principal sea más importante que aplicar el límite estrictamente.

```text
200 en menos de 100 ms → continuar normalmente
429 en menos de 100 ms → bloquear la descarga o el trabajo costoso
timeout/error de conexión → continuar normalmente (fail open)
```

Envía siempre la IPv4 pública del cliente original, no la dirección de una CDN, un proxy inverso, un balanceador de carga o una puerta de enlace NAT. Confía en los encabezados de IP reenviada solo cuando el remitente inmediato sea un proxy configurado explícitamente como fiable; de lo contrario, los clientes pueden falsificar direcciones para eludir el limitador o corromper sus contadores. Si no puedes recuperar de forma segura la IPv4 original del cliente, no uses ip4limit en ese punto de integración.

## Protección de descargas de archivos

Antes de iniciar una descarga grande o costosa, consulta a ip4limit por la dirección del usuario. Cuando la respuesta sea `429`, el backend puede:

- Devolver su propia respuesta `429`
- Negarse a generar una URL de descarga firmada
- Omitir una operación costosa de generación de archivos
- Registrar un evento de seguridad

Esto protege el trabajo del backend frente a solicitudes repetidas desde una dirección. No sustituye a una CDN, un firewall o la protección DDoS de red, porque el tráfico ya ha llegado a tu infraestructura.

## Webhook de exceso del límite

Con `BLOCKED_WEBHOOK_URL`, ip4limit envía de forma asíncrona una notificación la primera vez que una IP supera el límite en cada ventana, tanto en modo `observe` como `enforce`:

```bash
BLOCKED_WEBHOOK_URL=https://backend.example/internal/blocked-ip
```

```http
POST /internal/blocked-ip
Content-Type: application/json

{"ip":"203.0.113.10"}
```

El webhook nunca retrasa `/check`. Si la cola está llena o el envío falla, la notificación se descarta para proteger la estabilidad del limiter.

La entrega tiene estos límites:

- Las notificaciones entran en una cola limitada a 1.024 elementos.
- Un trabajador las entrega de forma secuencial.
- Cada entrega tiene un tiempo de espera de un segundo.
- Los fallos no se reintentan ni se notifican.
- Una cola llena descarta las notificaciones nuevas.

## Memoria y reinicio

La memoria crece con la cantidad de IPv4 únicas observadas desde el inicio del proceso. En Docker puedes comprobarla con:

```bash
docker stats ip4limit --no-stream
```

Un reinicio diario borra el estado en memoria y todos los contadores.

No existe deliberadamente un endpoint público de memoria. Exponer datos internos del proceso aumenta la superficie de ataque, mientras que el runtime del contenedor ya ofrece mediciones más seguras.

Puedes programar el reinicio diario así:

```cron
0 4 * * * /usr/bin/docker restart ip4limit
```

El reinicio también restablece todos los límites. Elige una hora de poca actividad adecuada para tu servicio.

## Lista de comprobación operativa

- Mantén ip4limit accesible únicamente desde el backend de confianza.
- Ajusta `LIMIT` e `INTERVAL` según el comportamiento legítimo observado.
- Usa un timeout de 100 ms y fail open si la disponibilidad es prioritaria.
- Sirve los archivos públicos grandes mediante una CDN o almacenamiento de objetos.
- Supervisa la memoria mediante herramientas del host o del contenedor.
- Reinicia diariamente si quieres limitar de forma sencilla el crecimiento del mapa en memoria.
- Trata el webhook como información de mejor esfuerzo, nunca como una transacción obligatoria.

## Cuándo usar ip4limit

### Cuando se dispara el tráfico desde una IP

Si una IPv4 pública envía de repente decenas de miles de solicitudes, MinIO y el backend siguen consumiendo recursos para procesarlas.

ip4limit deja pasar el tráfico hasta el límite y detiene las solicitudes adicionales antes de iniciar el trabajo costoso.

```text
Dentro del límite → 200 OK → continuar el trabajo
Fuera del límite  → 429    → detener el trabajo costoso
```

Empieza con `MODE=observe` para ver qué IP quedarían limitadas. Cuando encuentres un límite adecuado para el tráfico real, cambia a `MODE=enforce`.

### Cuando se solicitan objetos inexistentes de MinIO

Un atacante puede generar nombres de objetos aleatorios y obligar a MinIO a buscar archivos que no existen. En este caso, una instancia dedicada de ip4limit puede contar solo las respuestas `404 Not Found`. Los segmentos de vídeo correctos y los objetos existentes no aumentan el contador de 404.

```text
Objeto existente → servir normalmente
MinIO 404        → registrar un fallo
404 repetidos    → devolver 429 y bloquear brevemente solicitudes posteriores
```

### Notas de integración

- Usa la IPv4 pública del cliente original, no la dirección de una CDN, proxy, balanceador o puerta de enlace.
- Confía en encabezados de IP reenviada solo cuando procedan de proxies explícitamente fiables.
- Varios usuarios legítimos pueden compartir una IPv4 pública; mide primero con `MODE=observe`.
- Cerca del cambio de una ventana fija puede pasar casi `2 × LIMIT` en poco tiempo.
- Ejecuta procesos de ip4limit separados cuando las políticas de tráfico alto y 404 necesiten ajustes distintos.
- El 404 se registra después de llegar a MinIO. El backend debe guardar brevemente el resultado `429`, o usar el Webhook para que otro componente bloquee las solicitudes posteriores.
