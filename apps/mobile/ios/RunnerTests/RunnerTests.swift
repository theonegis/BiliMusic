import XCTest
@testable import Runner

final class RunnerTests: XCTestCase {
  func testRefreshesAnExpiredAddressOnlyOnceBeforeUsingTheNextCandidate() {
    var recovery = PlaybackStreamRecovery()
    XCTAssertEqual(recovery.afterFailure(httpStatus: 403, unsupported: false), .retry)
    XCTAssertEqual(recovery.candidate, 0)
    XCTAssertEqual(recovery.afterFailure(httpStatus: 403, unsupported: false), .retry)
    XCTAssertEqual(recovery.candidate, 1)
  }

  func testAbsenceOfAnotherCandidateOnlySkipsAfterConfirmedFormatFailures() {
    var recovery = PlaybackStreamRecovery()
    XCTAssertTrue(recovery.shouldSkipSourceError("no_audio"))
    XCTAssertFalse(recovery.shouldSkipSourceError("network"))
    XCTAssertFalse(recovery.shouldSkipSourceError("rate_limited"))
    XCTAssertEqual(recovery.afterFailure(httpStatus: nil, unsupported: true), .retry)
    XCTAssertTrue(recovery.shouldSkipSourceError("no_audio_candidate"))
    XCTAssertEqual(recovery.afterFailure(httpStatus: 503, unsupported: false), .retry)
    XCTAssertFalse(recovery.shouldSkipSourceError("no_audio"))
    XCTAssertFalse(recovery.shouldSkipSourceError("no_audio_candidate"))
    XCTAssertEqual(recovery.afterFailure(httpStatus: nil, unsupported: true), .stop)
  }

  func testSkipsAfterTheLastCandidateFailsWithAnUnsupportedFormat() {
    var recovery = PlaybackStreamRecovery()
    XCTAssertEqual(recovery.afterFailure(httpStatus: nil, unsupported: true), .retry)
    XCTAssertEqual(recovery.afterFailure(httpStatus: nil, unsupported: true), .retry)
    XCTAssertEqual(recovery.afterFailure(httpStatus: nil, unsupported: true), .skip)
  }

  func testNetworkFailureAndRateLimitStopWithoutSwitchingCandidates() {
    var recovery = PlaybackStreamRecovery()
    XCTAssertEqual(
      recovery.afterFailure(httpStatus: nil, networkFailure: true, unsupported: false), .stop)
    XCTAssertEqual(recovery.afterFailure(httpStatus: 429, unsupported: false), .stop)
    XCTAssertEqual(recovery.candidate, 0)
  }

  func testConfirmedProgressAllowsASeparateAddressRefreshAtTheSameQuality() {
    var recovery = PlaybackStreamRecovery()
    XCTAssertEqual(recovery.afterFailure(httpStatus: nil, unsupported: true), .retry)
    XCTAssertEqual(recovery.candidate, 1)
    XCTAssertEqual(recovery.afterFailure(httpStatus: 403, unsupported: false), .retry)
    recovery.confirmProgress()
    XCTAssertEqual(recovery.afterFailure(httpStatus: 403, unsupported: false), .retry)
    XCTAssertEqual(recovery.candidate, 1)
  }
}
