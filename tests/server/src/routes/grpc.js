// Service gRPC (plan 47) : les quatre modes, métadonnées, erreurs avec détails et
// server reflection. Son port est à part (`GRPC_PORT`) : HTTP/2 sans négociation.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import grpc from "@grpc/grpc-js";
import { loadSync } from "@grpc/proto-loader";
import { ReflectionService } from "@grpc/reflection";

const PROTOS = fileURLToPath(new URL("../../protos/", import.meta.url));
const MAX_DELAY_MS = 60_000;
const MAX_COUNT = 100_000;
const MAX_PADDING = 32 * 1024 * 1024;

const clamp = (value, max) => Math.min(Math.max(Number(value) || 0, 0), max);

/** Champ protobuf de longueur variable : `number` et ses octets. */
function field(number, bytes) {
  const data = Buffer.from(bytes);
  const length = [];
  let rest = data.length;
  do {
    length.push((rest & 0x7f) | (rest > 0x7f ? 0x80 : 0));
    rest >>>= 7;
  } while (rest);
  return Buffer.concat([Buffer.from([(number << 3) | 2, ...length]), data]);
}

/** Erreur avec `google.rpc.Status` : ErrorInfo et BadRequest. */
function failure(code, message) {
  const any = (type, value) =>
    field(3, Buffer.concat([field(1, `type.googleapis.com/google.rpc.${type}`), field(2, value)]));
  const info = Buffer.concat([
    field(1, "ORDER_UNKNOWN"),
    field(2, "orders.test"),
    field(3, Buffer.concat([field(1, "id"), field(2, "missing")])),
  ]);
  const violation = Buffer.concat([field(1, "id"), field(2, "identifiant inconnu")]);
  const metadata = new grpc.Metadata();
  metadata.set(
    "grpc-status-details-bin",
    Buffer.concat([
      Buffer.from([0x08, code]),
      field(2, message),
      any("ErrorInfo", info),
      any("BadRequest", field(1, violation)),
    ]),
  );
  return { code, details: message, metadata };
}

const order = (sequence, id = `order-${sequence}`) => ({
  id,
  state: "ORDER_STATE_PAID",
  total: { currency: "EUR", units: 1200 + sequence },
  lines: [{ sku: "book", quantity: sequence }],
  labels: { tenant: "acme" },
  created_at: { seconds: 1767225600, nanos: 0 },
  sequence,
});

const service = {
  GetOrder(call, reply) {
    const { id } = call.request;
    if (id === "missing") return reply(failure(grpc.status.NOT_FOUND, "commande inconnue : é"));
    reply(null, order(1, id));
  },
  WatchOrders(call) {
    const count = clamp(call.request.count, MAX_COUNT);
    let sent = 0;
    const next = () => {
      if (call.cancelled) return;
      if (sent === count) {
        const code = call.request.fail_code;
        return code ? call.emit("error", failure(code, "flux interrompu")) : call.end();
      }
      sent += 1;
      const free = call.write(order(sent));
      const delay = clamp(call.request.delay_ms, MAX_DELAY_MS);
      if (delay) setTimeout(next, delay);
      else if (free) setImmediate(next);
      else call.once("drain", next);
    };
    next();
  },
  RecordLines(call, reply) {
    const summary = { lines: 0, quantity: 0 };
    call.on("data", (line) => {
      summary.lines += 1;
      summary.quantity += line.quantity;
    });
    call.on("end", () => reply(null, summary));
  },
  Chat(call) {
    call.on("data", (message) => call.write(message));
    call.on("end", () => call.end());
  },
  Inspect(call, reply) {
    const metadata = {};
    for (const [name, value] of Object.entries(call.metadata.getMap())) {
      metadata[name] = Buffer.isBuffer(value) ? value.toString("base64") : value;
    }
    const headers = new grpc.Metadata();
    headers.set("x-served-by", "u-fetch");
    call.sendMetadata(headers);
    const trailers = new grpc.Metadata();
    trailers.set("x-cost", "3");
    trailers.set("x-trace-bin", Buffer.from([1, 2, 255]));
    const padding = "x".repeat(clamp(call.request.padding, MAX_PADDING));
    setTimeout(
      () => reply(null, { metadata, padding }, trailers),
      clamp(call.request.delay_ms, MAX_DELAY_MS),
    );
  },
};

/**
 * Serveur gRPC ; `tls` : certificat de test, et reflection `v1alpha` seulement, comme
 * les serveurs anciens.
 */
export function grpcServer({ tls = false } = {}) {
  const definition = loadSync("orders.proto", {
    includeDirs: [PROTOS],
    keepCase: true,
    enums: String,
    longs: Number,
    defaults: true,
  });
  const server = new grpc.Server({ "grpc.max_receive_message_length": 64 * 1024 * 1024 });
  server.addService(definition["orders.v1.OrderService"], service);
  new ReflectionService(definition).addToServer(server);
  if (tls) server.unregister("/grpc.reflection.v1.ServerReflection/ServerReflectionInfo");
  const certs = new URL("../../certs/", import.meta.url);
  const credentials = tls
    ? grpc.ServerCredentials.createSsl(null, [
        {
          private_key: readFileSync(new URL("server.key", certs)),
          cert_chain: readFileSync(new URL("server.crt", certs)),
        },
      ])
    : grpc.ServerCredentials.createInsecure();
  return {
    listen: (port, host) =>
      new Promise((resolve, reject) =>
        server.bindAsync(`${host}:${port}`, credentials, (error, bound) =>
          error ? reject(error) : resolve(`${tls ? "grpcs" : "grpc"}://${host}:${bound}`),
        ),
      ),
    close: () => server.forceShutdown(),
  };
}
