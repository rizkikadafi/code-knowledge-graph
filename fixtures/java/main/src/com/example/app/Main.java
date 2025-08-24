package com.example.app;

import com.example.util.Outer;
import com.example.helpers.*;

public class Main extends Application {
    Foo myParameter;

    public Main() {
        myParameter = new Foo();
    }

    @Traceable
    public void main() {
        if (this.myParameter.bar() instanceof Bar bar) {
            bar.baz();
        }

        myParameter.executor.execute(Executor::executeFn);
        await(() -> super.run());

        // Cross-package usage with wildcard import
        Outer o = Outer.make();
        o.outerMethod();

        // Nested class usage
        Outer.Inner inner = new Outer.Inner();
        inner.innerMethod();
        Outer.Inner.innerStatic();

        // Another class in util package
        Helpers.doHelp();
    }

    public void await(Runnable fn) {
        fn.run();
    }
}


