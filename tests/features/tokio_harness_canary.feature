Feature: Tokio harness suspension contracts
  Scenario: A suspended async step mutates borrowed world state
    Given a tokio harness world with an empty event log
    When a synchronous step records "sync"
    And an async step waits for a controlled signal and records "async"
    Then the event log records the mixed step order
    And the controlled signal value is 7
    And the harness runtime stayed current and local after suspension

  Scenario: A fallible async step returns a value after suspending
    Given a tokio harness world with an empty event log
    When a fallible async step suspends and returns 11
    Then the fallible value 11 is observed
