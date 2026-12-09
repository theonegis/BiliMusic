import AVFoundation
import Foundation
import UniformTypeIdentifiers

/// AVFoundation uses a resource loader so Bilibili CDN request headers travel
/// with both the initial request and subsequent seeks.
final class AudioResourceLoader: NSObject, AVAssetResourceLoaderDelegate, URLSessionDataDelegate, @unchecked Sendable {
  let assetURL: URL
  let queue = DispatchQueue(label: "cn.tzy.bilimusic.media-range")
  private let source: URL
  private let headers: [String: String]
  private let type: String
  private var requests: [Int: AVAssetResourceLoadingRequest] = [:]
  private var httpError: Int?
  private var session: URLSession!

  var lastHttpError: Int? { queue.sync { httpError } }

  init?(url: URL, headers: [String: String], mime: String) {
    guard var address = URLComponents(url: url, resolvingAgainstBaseURL: false),
          ["http", "https"].contains(address.scheme) else { return nil }
    address.scheme = "bilimusic-audio"
    guard let customURL = address.url else { return nil }
    source = url
    assetURL = customURL
    self.headers = headers
    type = UTType(mimeType: mime)?.identifier ?? UTType.mpeg4Audio.identifier
    super.init()
    let delegates = OperationQueue()
    delegates.maxConcurrentOperationCount = 1
    delegates.underlyingQueue = queue
    let config = URLSessionConfiguration.ephemeral
    config.timeoutIntervalForRequest = 20
    config.timeoutIntervalForResource = 900
    session = URLSession(configuration: config, delegate: self, delegateQueue: delegates)
  }

  func close() {
    session.invalidateAndCancel()
  }

  func resourceLoader(
    _ resourceLoader: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest
  ) -> Bool {
    var outbound = URLRequest(url: source)
    for (field, value) in headers { outbound.setValue(value, forHTTPHeaderField: field) }
    if let requested = request.dataRequest {
      let start = max(requested.requestedOffset, requested.currentOffset)
      let end = requested.requestedOffset + Int64(requested.requestedLength) - 1
      let range = requested.requestsAllDataToEndOfResource ? "bytes=\(start)-" : "bytes=\(start)-\(max(start, end))"
      outbound.setValue(range, forHTTPHeaderField: "Range")
    } else {
      outbound.setValue("bytes=0-0", forHTTPHeaderField: "Range")
    }
    let task = session.dataTask(with: outbound)
    requests[task.taskIdentifier] = request
    task.resume()
    return true
  }

  func resourceLoader(
    _ loader: AVAssetResourceLoader, didCancel request: AVAssetResourceLoadingRequest
  ) {
    guard let id = requests.first(where: { $0.value === request })?.key else { return }
    requests.removeValue(forKey: id)
    session.getAllTasks { tasks in tasks.first(where: { $0.taskIdentifier == id })?.cancel() }
  }

  func urlSession(
    _ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void
  ) {
    let id = dataTask.taskIdentifier
    guard let request = requests[id], let http = response as? HTTPURLResponse else {
      completionHandler(.cancel)
      return
    }
    let start = request.dataRequest.map { max($0.currentOffset, $0.requestedOffset) } ?? 0
    guard [200, 206].contains(http.statusCode), http.statusCode != 200 || start == 0 else {
      httpError = http.statusCode
      requests.removeValue(forKey: id)
      request.finishLoading(with: URLError(.badServerResponse))
      completionHandler(.cancel)
      return
    }

    if let info = request.contentInformationRequest {
      info.contentType = type
      info.isByteRangeAccessSupported = http.statusCode == 206
        || http.value(forHTTPHeaderField: "Accept-Ranges")?.lowercased() == "bytes"
      let length = http.value(forHTTPHeaderField: "Content-Range")?
        .split(separator: "/").last.flatMap { Int64($0) }
      if let length, length >= 0 {
        info.contentLength = length
      } else if response.expectedContentLength >= 0 && http.statusCode == 200 {
        info.contentLength = response.expectedContentLength
      }
    }
    if request.dataRequest == nil {
      requests.removeValue(forKey: id)
      request.finishLoading()
      completionHandler(.cancel)
    } else {
      completionHandler(.allow)
    }
  }

  func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
    guard let input = requests[dataTask.taskIdentifier]?.dataRequest else { return }
    if input.requestsAllDataToEndOfResource {
      input.respond(with: data)
      return
    }
    let remaining = input.requestedOffset + Int64(input.requestedLength)
      - max(input.requestedOffset, input.currentOffset)
    guard remaining > 0 else { return }
    input.respond(with: data.count > remaining ? Data(data.prefix(Int(remaining))) : data)
    if data.count >= remaining, let completed = requests.removeValue(forKey: dataTask.taskIdentifier) {
      completed.finishLoading()
      dataTask.cancel()
    }
  }

  func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
    guard let request = requests.removeValue(forKey: task.taskIdentifier) else { return }
    if let error { request.finishLoading(with: error) } else { request.finishLoading() }
  }
}
