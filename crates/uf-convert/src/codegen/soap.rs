//! Générateurs SOAP : zeep, JAX-WS, WCF et `SoapClient` de PHP. Chacun envoie
//! l'enveloppe telle qu'elle est écrite ; hors SOAP, repli sur le client HTTP du
//! même langage.

use super::dynamic::{render_php_curl, single_quoted};
use super::jvm::{cs_string, java_string, render_csharp_httpclient, render_java_httpclient};
use super::python::{py_string, render_python_requests};
use super::{
    CodeGen, CodegenBody, CodegenHeader, CodegenOptions, CodegenRequest, finish, header, indent,
    is_https,
};

struct SoapParts<'a> {
    envelope: &'a str,
    /// SOAP 1.2.
    v12: bool,
    action: String,
    /// Headers que le client SOAP n'écrit pas lui-même.
    headers: Vec<&'a CodegenHeader>,
}

/// Enveloppe d'une requête ; `None` hors SOAP, ou avec des pièces jointes.
fn soap_parts(request: &CodegenRequest) -> Option<SoapParts<'_>> {
    let CodegenBody::Text(envelope) = &request.body else {
        return None;
    };
    let kind = header(request, "content-type")?;
    let mut parameters = kind.split(';').map(str::trim);
    let media = parameters.next()?;
    let v12 = media.eq_ignore_ascii_case("application/soap+xml");
    if !(v12 || media.eq_ignore_ascii_case("text/xml")) || !envelope.contains("Envelope") {
        return None;
    }
    let action = match v12 {
        true => parameters.find_map(|p| p.strip_prefix("action=")),
        false => header(request, "soapaction"),
    };
    Some(SoapParts {
        envelope,
        v12,
        action: action.unwrap_or_default().trim_matches('"').to_owned(),
        headers: request
            .headers
            .iter()
            .filter(|h| {
                !["content-type", "content-length", "soapaction"]
                    .iter()
                    .any(|own| h.name.eq_ignore_ascii_case(own))
            })
            .collect(),
    })
}

fn render_zeep(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let Some(soap) = soap_parts(request) else {
        return render_python_requests(request, options);
    };
    let i1 = indent(options, 1);
    let headers: String = request
        .headers
        .iter()
        .map(|h| format!("{i1}{}: {},\n", py_string(&h.name), py_string(&h.value)))
        .collect();
    format!(
        "from zeep.transports import Transport\n\nenvelope = {}\nheaders = {{\n{headers}}}\n\nresponse = Transport().post({}, envelope.encode(\"utf-8\"), headers)\nprint(response.text)",
        py_string(soap.envelope),
        py_string(&request.url)
    )
}

fn render_jaxws(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let Some(soap) = soap_parts(request) else {
        return render_java_httpclient(request, options);
    };
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let (binding, protocol) = match soap.v12 {
        true => ("SOAP12HTTP_BINDING", "SOAP_1_2_PROTOCOL"),
        false => ("SOAP11HTTP_BINDING", "SOAP_1_1_PROTOCOL"),
    };
    let headers: String = soap
        .headers
        .iter()
        .map(|h| {
            format!(
                "{i2}headers.put({}, List.of({}));\n",
                java_string(&h.name),
                java_string(&h.value)
            )
        })
        .collect();
    format!(
        "import jakarta.xml.soap.*;\nimport jakarta.xml.ws.*;\nimport jakarta.xml.ws.handler.MessageContext;\nimport jakarta.xml.ws.soap.SOAPBinding;\nimport java.io.ByteArrayInputStream;\nimport java.nio.charset.StandardCharsets;\nimport java.util.*;\nimport javax.xml.namespace.QName;\n\npublic class Main {{\n{i1}public static void main(String[] args) throws Exception {{\n{i2}String envelope = {envelope};\n{i2}QName port = new QName(\"urn:client\", \"Port\");\n{i2}Service service = Service.create(new QName(\"urn:client\", \"Service\"));\n{i2}service.addPort(port, SOAPBinding.{binding}, {url});\n{i2}Dispatch<SOAPMessage> dispatch =\n{i2}{i2}service.createDispatch(port, SOAPMessage.class, Service.Mode.MESSAGE);\n{i2}Map<String, List<String>> headers = new LinkedHashMap<>();\n{headers}{i2}Map<String, Object> context = dispatch.getRequestContext();\n{i2}context.put(MessageContext.HTTP_REQUEST_HEADERS, headers);\n{i2}context.put(BindingProvider.SOAPACTION_USE_PROPERTY, true);\n{i2}context.put(BindingProvider.SOAPACTION_URI_PROPERTY, {action});\n{i2}SOAPMessage message = MessageFactory.newInstance(SOAPConstants.{protocol})\n{i2}{i2}.createMessage(new MimeHeaders(),\n{i2}{i2}{i1}new ByteArrayInputStream(envelope.getBytes(StandardCharsets.UTF_8)));\n{i2}dispatch.invoke(message).writeTo(System.out);\n{i1}}}\n}}",
        envelope = java_string(soap.envelope),
        url = java_string(&request.url),
        action = java_string(&soap.action),
    )
}

fn render_wcf(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let Some(soap) = soap_parts(request) else {
        return render_csharp_httpclient(request, options);
    };
    let i1 = indent(options, 1);
    let version = if soap.v12 { "Soap12" } else { "Soap11" };
    let transport = if is_https(&request.url) {
        "HttpsTransportBindingElement"
    } else {
        "HttpTransportBindingElement"
    };
    let headers: String = soap
        .headers
        .iter()
        .map(|h| {
            format!(
                "http.Headers[{}] = {};\n",
                cs_string(&h.name),
                cs_string(&h.value)
            )
        })
        .collect();
    format!(
        "using System;\nusing System.IO;\nusing System.ServiceModel;\nusing System.ServiceModel.Channels;\nusing System.Text;\nusing System.Xml;\n\nvar envelope = {envelope};\nvar version = MessageVersion.CreateVersion(EnvelopeVersion.{version}, AddressingVersion.None);\nvar binding = new CustomBinding(\n{i1}new TextMessageEncodingBindingElement(version, Encoding.UTF8),\n{i1}new {transport}());\nvar factory = new ChannelFactory<IRequestChannel>(binding, new EndpointAddress({url}));\nvar channel = factory.CreateChannel();\nchannel.Open();\n\nvar http = new HttpRequestMessageProperty();\n{headers}using var reader = XmlReader.Create(new StringReader(envelope));\nvar message = Message.CreateMessage(reader, int.MaxValue, version);\nmessage.Headers.Action = {action};\nmessage.Properties[HttpRequestMessageProperty.Name] = http;\nConsole.WriteLine(channel.Request(message));",
        envelope = cs_string(soap.envelope),
        url = cs_string(&request.url),
        action = cs_string(&soap.action),
    )
}

fn render_php_soap(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let Some(soap) = soap_parts(request) else {
        return render_php_curl(request, options);
    };
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let version = if soap.v12 { "SOAP_1_2" } else { "SOAP_1_1" };
    let headers: String = soap
        .headers
        .iter()
        .map(|h| {
            let line = format!("{}: {}", h.name, h.value);
            format!("{i2}{},\n", single_quoted(&line))
        })
        .collect();
    format!(
        "<?php\n$url = {url};\n$envelope = {envelope};\n$context = stream_context_create(['http' => [\n{i1}'header' => implode(\"\\r\\n\", [\n{headers}{i1}]),\n]]);\n$client = new SoapClient(null, [\n{i1}'location' => $url,\n{i1}'uri' => 'urn:client',\n{i1}'soap_version' => {version},\n{i1}'stream_context' => $context,\n]);\necho $client->__doRequest($envelope, $url, {action}, {version});\n",
        envelope = single_quoted(soap.envelope),
        url = single_quoted(&request.url),
        action = single_quoted(&soap.action),
    )
}

macro_rules! generator {
    ($name:ident, $id:literal, $label:literal, $render:ident) => {
        #[derive(Debug)]
        pub struct $name;
        impl CodeGen for $name {
            fn id(&self) -> &'static str {
                $id
            }
            fn label(&self) -> &'static str {
                $label
            }
            fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
                finish($render, request, options)
            }
        }
    };
}

generator!(SoapZeep, "soap-zeep", "SOAP Python zeep", render_zeep);
generator!(SoapJaxWs, "soap-jaxws", "SOAP Java JAX-WS", render_jaxws);
generator!(SoapWcf, "soap-wcf", "SOAP C# WCF", render_wcf);
generator!(SoapPhp, "soap-php", "SOAP PHP SoapClient", render_php_soap);
