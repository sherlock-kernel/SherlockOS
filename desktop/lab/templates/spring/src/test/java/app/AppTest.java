package app;

import static org.assertj.core.api.Assertions.assertThat;

import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;

/** Needs the dev database: make test starts it first. */
@SpringBootTest
class AppTest {
    @Autowired
    App app;

    @Test
    void reachesTheDatabase() {
        assertThat(app.hello()).startsWith("Hello from {{name}}! PostgreSQL");
    }
}
