# Guía de uso de ip4limit

> Un servicio IPv4 pequeño y rápido para proteger operaciones costosas del backend.

## El problema que resuelve

Las descargas grandes y la generación de archivos pueden consumir mucho ancho de banda y CPU cuando una misma persona las solicita repetidamente. Antes de iniciar ese trabajo, el backend entrega la IPv4 del cliente a ip4limit.

![Flujo de decisión de ip4limit](../static/ip4limit-flow.svg)

- `200 OK`: la dirección está dentro del límite; continúa la lógica normal.
- `429 Too Many Requests`: superó el límite; bloquea la descarga o la operación costosa.
- Si no hay respuesta, recomendamos esperar como máximo 100 ms y continuar normalmente (fail open).

## Cómo funciona

```text
window_id = unix_timestamp_seconds / INTERVAL
```

Por cada IPv4 solamente se guardan el `window_id` actual y el `count`. Las primeras `LIMIT` solicitudes reciben `200`; las siguientes reciben `429`. El contador se reinicia cuando esa dirección vuelve en una ventana nueva.

## Instalación 1 — Imagen oficial de Docker

En producción recomendamos fijar la versión para obtener despliegues reproducibles.

```bash
docker pull kimc1992/ip4limit-core:0.1.0
docker network create backend-private

docker run -d \
  --name ip4limit \
  --restart unless-stopped \
  --network backend-private \
  -e LIMIT=20 \
  -e INTERVAL=60 \
  kimc1992/ip4limit-core:0.1.0
```

Conecta el backend a `backend-private` y llama a `http://ip4limit:3000`. No hace falta publicar el puerto.

## Instalación 2 — Kubernetes

Después de clonar el repositorio, aplica el manifiesto compartido:

```bash
kubectl apply -f docs/kubernetes.yaml
```

El manifiesto utiliza la imagen oficial `0.1.0`, una réplica, un servicio `ClusterIP` privado, sondas de salud, límites de recursos y ejecución sin root. El backend llama a `http://ip4limit:3000` dentro del clúster. No crees un Ingress o LoadBalancer público.

## Instalación 3 — Compilar desde Git

Requiere Rust 1.86 o posterior.

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=20 INTERVAL=60 ./target/release/ip4limit
```

## Configuración

| Variable | Obligatoria | Predeterminado | Descripción |
| --- | --- | --- | --- |
| `LIMIT` | Sí | — | Solicitudes permitidas por IPv4 y ventana |
| `INTERVAL` | Sí | — | Duración de la ventana en segundos; mayor que 0 |
| `PORT` | No | `3000` | Puerto de escucha IPv4 |
| `BLOCKED_WEBHOOK_URL` | No | — | URL HTTP(S) llamada cuando una IP se bloquea por primera vez |

## Llamar a la API

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
curl -i http://127.0.0.1:3000/health
```

El backend debe obtener la IPv4 real desde un proxy o una configuración de servidor de confianza. `/check/{ipv4}` solo debe estar disponible en una red privada.

## Lógica recomendada para el backend

```text
200 en menos de 100 ms → continuar normalmente
429 en menos de 100 ms → bloquear la descarga o el trabajo costoso
timeout/error de conexión → continuar normalmente (fail open)
```

## Webhook de bloqueo

Con `BLOCKED_WEBHOOK_URL`, ip4limit envía de forma asíncrona una notificación la primera vez que una IP se bloquea en cada ventana:

```json
{"ip":"203.0.113.10"}
```

El webhook nunca retrasa `/check`. Si la cola está llena o el envío falla, la notificación se descarta para proteger la estabilidad del limiter.

## Memoria y reinicio

La memoria crece con la cantidad de IPv4 únicas observadas desde el inicio del proceso. En Docker puedes comprobarla con:

```bash
docker stats ip4limit --no-stream
```

Un reinicio diario borra el estado en memoria y todos los contadores.
